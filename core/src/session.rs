//! The session: the one door between a request and the driver (rule 1).
//!
//! Every `observe` and every step of `act` is classified by the policy gate first; consent and
//! confirmation are asked through the shell; the driver wrapper then re-reads the target
//! (gate step 5) and runs it. Nothing else in the crate can reach the driver.

use crate::annotate::{Area, MAX_ON_SCREEN, Overlay, Place, Shape, ShapeKind};
use crate::driver::{Driver, DriverError, INPUT, STOPPED, Step};
pub use crate::driver::{Facts, Snapshot};
use crate::hands::Hands;
use crate::log::{ActionLog, now_ms};
use crate::policy::{
    Action, Decision, MAX_ACTIONS, MAX_IDLE_SECS, Op, Refusal, Settings, Target, Turn, classify,
    is_format,
};
use crate::profile::Timings;
use crate::router::{self, Command};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_STEPS: usize = 8;
const DENIALS_TO_END_TURN: u32 = 2;
/// A window read ahead of the request is used, and kept, for this long (spec: Reading apps as text).
pub const AHEAD: Duration = Duration::from_secs(2);

const READ: Action = Action {
    op: Op::Observe,
    text: None,
    key: None,
};
/// The code of a step that could not bring its app forward.
const NOT_ACTIVATED: &str = "ACTIVATE";

/// The person's answer about an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Consent {
    NotNow,
    /// Until ClickWing quits.
    Session,
    /// The shell has added the app to the settings.
    Always,
}

/// What `TargetProbe` finds about an element and its window's default button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultButton {
    /// The window has none.
    No,
    /// The window or sheet has one, so Return there presses it.
    InWindow,
    /// The element is it.
    This,
}

/// What the confirmation panel shows. All of it is the gate's but the reason.
#[derive(Debug, Clone, PartialEq)]
pub struct Confirmation {
    pub sentence: String,
    /// The text to type, the option to choose or the line a terminal would run, in full.
    pub detail: Option<String>,
    /// The model's own words: drawn as model content.
    pub reason: Option<String>,
    /// The real target, for the outline: its window and its place on screen.
    pub window: Option<u32>,
    pub target: Option<Area>,
}

/// What only the trusted shell can do or know: who signed an app, the person's answers, which
/// button is a dialog's default, and bringing an app forward.
pub trait Shell {
    /// Bundle ID and signing team of an app, by the name the model uses.
    fn identify(&self, app: &str) -> Option<(String, String)>;
    fn consent(&mut self, app: &str, bundle_id: &str, team_id: &str) -> Consent;
    /// The confirmation panel. False when declined or after 30 seconds.
    fn confirm(&mut self, about: &Confirmation) -> bool;
    /// `TargetProbe`, about the default button of the element's window or sheet.
    fn default_button(&self, app: &str, facts: &Facts) -> DefaultButton;
    /// Bring an app forward (fast path only). False if it could not.
    fn activate(&mut self, bundle_id: &str) -> bool;
    /// Ask a running app with no window to open one, without bringing it forward.
    fn open_window(&mut self, _bundle_id: &str) {}
    /// `TargetProbe`: whether this text element is rich text, whose page never hears a set
    /// value. Web text areas count: the accessibility tree cannot tell them from editors.
    fn is_rich_text(&self, app: &str, facts: &Facts) -> bool;
    /// Scroll this area by one screenful, by its scroll bar. Some(false): nothing moved. None:
    /// it has no bar to set, so the driver scrolls.
    fn scroll(&mut self, _app: &str, _area: &Facts, _direction: &str) -> Option<bool> {
        None
    }
    /// Bundle ID of the frontmost app.
    fn frontmost(&self) -> Option<String>;
    /// The panel: "ClickWing needs to bring <app> to the front to type here. Allow for this
    /// turn?" False when declined.
    fn allow_forward(&mut self, app: &str) -> bool;
    /// Bring the app to the front and raise the window holding this element. Never the
    /// driver: the shell activates. False if it could not.
    fn bring_forward(&mut self, app: &str, facts: &Facts) -> bool;
    /// The turn is paused from the next step on, and why, for the person. Returns at once.
    fn pause(&mut self, _why: &str) {}
    /// Asked before every step. Waits while the turn is paused, and says whether it had to.
    fn hold(&mut self) -> bool {
        false
    }
    /// `ask_user`: the question and up to 4 choices. None when dismissed.
    fn ask(&mut self, question: &str, choices: &[String]) -> Option<String>;
    /// One line for the request panel, such as "Reading Mail". Shown, never kept.
    fn progress(&mut self, _line: &str) {}
    /// The app the turn is in, and its window once it has been read: the working indicator.
    fn working(&mut self, _app: &str, _window: Option<u32>) {}
    /// Dry-run: outline what this step would have acted on.
    fn preview(&mut self, _window: u32, _target: Area) {}
    /// `annotate`: remove the model's shapes first if `clear`, then add these.
    fn draw(&mut self, _clear: bool, _shapes: &[Shape]) {}
}

/// One step as the tool contract's `act` gives it, already validated against the schema.
#[derive(Debug, Default, Clone)]
pub struct Request {
    pub op: Option<Op>,
    pub target: Option<String>,
    pub app: Option<String>,
    pub text: Option<String>,
    pub key: Option<String>,
    pub direction: Option<String>,
    /// Why, in the model's words, for the confirmation panel. The gate never reads it.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Executed,
    /// Dry-run: it passed the gate and was not done.
    Previewed,
    DeniedByUser,
    Blocked,
    Stale,
    Aborted,
    Limit,
    Invalid,
    DriverError,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Executed => "executed",
            Status::Previewed => "previewed",
            Status::DeniedByUser => "denied_by_user",
            Status::Blocked => "blocked",
            Status::Stale => "stale",
            Status::Aborted => "aborted",
            Status::Limit => "limit",
            Status::Invalid => "invalid",
            Status::DriverError => "driver_error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepResult {
    pub status: Status,
    pub tier: u8,
    /// The rule that refused or raised the step, for the action log.
    pub rule: Option<String>,
    pub confirmed: bool,
    /// The driver's error code for `driver_error`, such as `TIMEOUT`.
    pub error: Option<String>,
    /// Why a step was refused as invalid (`rich_text`, `focus_web`); `focus_moved` when the
    /// step took the front and the core gave it back; `person_switched` when the person moved
    /// it, so it stayed; `brought_forward` when it typed with the app in front. Not in the tool result: DECISIONS.md, D17 and D18.
    pub note: Option<&'static str>,
}

pub struct ActResult {
    pub results: Vec<StepResult>,
    /// A fresh tree of the last app touched: untrusted screen content.
    pub tree: Option<Snapshot>,
}

/// The front app's window, read before the request was sent.
struct Ahead {
    at: Instant,
    bundle_id: String,
    snap: Snapshot,
}

pub struct Session<S: Shell> {
    driver: Driver,
    pub shell: S,
    pub settings: Settings,
    /// Dry-run: the gate runs every check and no step is done.
    pub dry_run: bool,
    pub log: ActionLog,
    /// Set from any thread to stop the turn, without waiting for a step that is running.
    /// Whoever sets it clears it before the next turn.
    pub stop: Arc<AtomicBool>,
    /// What the person does meanwhile, from the app's event tap.
    pub hands: Arc<Hands>,
    /// (bundle ID, signing team) of the apps allowed with "This session".
    pub granted: Arc<Mutex<Vec<(String, String)>>>,
    /// The ref the current step acts on, and the model's reason, for the confirmation panel.
    on: Option<String>,
    reason: Option<String>,
    turn: Turn,
    recent: VecDeque<Instant>,
    last_input: Instant,
    denials: u32,
    overlay: Overlay,
    ahead: Option<Ahead>,
    pub times: Timings,
}

impl<S: Shell> Session<S> {
    pub fn new(
        bin: PathBuf,
        home: PathBuf,
        latency_log: PathBuf,
        shell: S,
        settings: Settings,
    ) -> Result<Self, String> {
        let driver = Driver::start(bin, home, latency_log).map_err(|e| match e {
            DriverError::Failed { message, .. } => message,
            DriverError::Stale { .. } => "the driver gave no answer".into(),
        })?;
        Ok(Session {
            driver,
            shell,
            settings,
            dry_run: false,
            log: ActionLog::default(),
            stop: Arc::default(),
            hands: Arc::default(),
            granted: Arc::default(),
            on: None,
            reason: None,
            turn: Turn::default(),
            recent: VecDeque::new(),
            last_input: Instant::now(),
            denials: 0,
            overlay: Overlay::default(),
            ahead: None,
            times: Timings::default(),
        })
    }

    /// The bundled driver, in the app's helper folder.
    pub fn driver_in(helpers: &Path) -> PathBuf {
        helpers.join("agent-desktop")
    }

    /// The person spoke or typed: a new turn starts with fresh limits, and with nothing on disk
    /// but the window that was read ahead for it, if it is still the one in front.
    pub fn begin_turn(&mut self) {
        let ahead = self.ahead.take();
        let ahead = ahead.filter(|a| a.at.elapsed() < AHEAD);
        match ahead.filter(|a| self.shell.frontmost().as_deref() == Some(&*a.bundle_id)) {
            Some(a) => self.ahead = Some(a),
            None => self.end_turn(),
        }
        self.times = Timings::default();
        (self.driver.stop, self.driver.hands) = (self.stop.clone(), self.hands.clone());
        self.turn = Turn::default();
        self.log.turn = now_ms();
        self.recent.clear();
        self.last_input = Instant::now();
        self.denials = 0;
    }

    /// No screen content stays on disk after a turn (rule 3).
    pub fn end_turn(&mut self) {
        self.ahead = None;
        let _ = self.driver.wipe();
        self.overlay.end_turn();
    }

    /// One line in the latency log for the turn that has ended.
    pub fn log_times(&self, engine: &str, fast: bool) {
        self.driver
            .log(self.times.line(self.log.turn, engine, fast));
    }

    /// Reads the front app's window before the request is there, so that a fast command need
    /// not wait for it. Only an app that is already allowed: nobody is asked.
    pub fn read_ahead(&mut self) {
        self.begin_turn();
        self.end_turn();
        let at = Instant::now();
        let Some(bundle_id) = self.shell.frontmost() else {
            return;
        };
        let Some(app) = self.driver.app_name(&bundle_id) else {
            return;
        };
        let Some(target) = self.app_target(&app) else {
            return;
        };
        let allowed = classify(&READ, &target, &self.turn, &self.settings);
        if !matches!(allowed, Decision::Allow { .. }) || self.decide(&READ, &target, false).is_err()
        {
            return;
        }
        // Another app of the same name could be the one that is read.
        if target.bundle_id == bundle_id
            && let Ok(snap) = self.driver.whole(&app)
        {
            self.ahead = Some(Ahead {
                at,
                bundle_id,
                snap,
            });
        }
    }

    /// Deletes a window that was read ahead and that no request came for in time.
    pub fn forget_ahead(&mut self) {
        if self.ahead.as_ref().is_some_and(|a| a.at.elapsed() >= AHEAD) {
            self.end_turn();
        }
    }

    /// Carries out a request that the router knows, with no engine. None: it is the engine's, and
    /// nothing has been done. The screen was read for the router alone, so it then counts as unread.
    pub fn fast(&mut self, text: &str) -> Option<StepResult> {
        let start = self.times.mark();
        let command = router::parse(text);
        self.times.route = self.times.since(start);
        let done = self.run_fast(&command?);
        if done.is_none() {
            self.ahead = None;
            let _ = self.driver.wipe();
            self.turn.read_apps.clear();
        }
        done
    }

    fn run_fast(&mut self, command: &Command) -> Option<StepResult> {
        let mut r = Request::default();
        if let Command::Activate(app) = command {
            let start = self.times.mark();
            self.shell.identify(app)?;
            self.times.route += self.times.since(start);
            (r.op, r.app) = (Some(Op::Activate), Some(app.clone()));
        } else {
            let start = (self.times.sent, Duration::ZERO);
            let ahead = self.ahead.as_ref().map(|a| a.snap.app.clone());
            let app = ahead.or_else(|| self.frontmost_app())?;
            let snap = match self.read_app(&app, None, true) {
                Ok(snap) => snap,
                Err(e) if e.status == Status::DriverError => return None,
                Err(e) => return Some(e),
            };
            self.times.observe.push(self.times.since(start));
            let start = self.times.mark();
            match command {
                Command::Scroll(direction) => {
                    (r.op, r.direction) = (Some(Op::Scroll), Some(direction.to_string()));
                    r.target = Some(router::scroll_area(&snap.tree)?);
                }
                // What the skeleton leaves out could have the same label.
                Command::Click(_) if snap.skeleton => return None,
                Command::Click(label) => {
                    r.op = Some(Op::Click);
                    r.target = Some(router::named(&snap.tree, label)?);
                }
                Command::Press(key) => {
                    (r.op, r.key) = (Some(Op::Press), Some(key.to_string()));
                    r.app = Some(app);
                }
                Command::Activate(_) | Command::Stop => return None,
            }
            self.times.route += self.times.since(start);
        }
        let (result, _, _) = self.told_step(&r);
        // The screen had changed, or the app is not running: nothing was done.
        let undone =
            result.status == Status::Stale || result.error.as_deref() == Some(NOT_ACTIVATED);
        (!undone).then_some(result)
    }

    /// `ask_user`. The person's answer is input from them, so the turn clock starts again.
    pub fn ask(&mut self, question: &str, choices: &[String]) -> Option<String> {
        self.person(|shell| shell.ask(question, choices))
    }

    /// `annotate`, with arguments that `tools::validate` has passed. Err is why it is `invalid`,
    /// and then nothing is drawn. Every shape belongs to a window this turn has read, so the
    /// gate has allowed its app, and drawing never calls the driver to find a window.
    pub fn annotate(&mut self, args: &Value) -> Result<(), String> {
        self.turn_left()?;
        let shapes: Vec<&Value> = args["shapes"].as_array().into_iter().flatten().collect();
        let by_place = |s: &&&Value| s["shape"] != "clear" && s["ref"].is_null();
        let mut window = None;
        if shapes.iter().any(|s| by_place(&s)) {
            let app = args["app"].as_str().map(str::to_string);
            let app = app.or_else(|| self.frontmost_app());
            window = app.and_then(|a| self.driver.window(&a));
        }
        let (mut clear, mut drawn) = (false, Vec::new());
        for (i, s) in shapes.iter().enumerate() {
            let kind = match s["shape"].as_str() {
                Some("outline") => ShapeKind::Outline,
                Some("arrow") => ShapeKind::Arrow,
                Some("label") => ShapeKind::Label,
                Some("checklist") => ShapeKind::Checklist,
                _ => {
                    clear = true;
                    drawn.clear();
                    continue;
                }
            };
            let at = match s["ref"].as_str() {
                Some(r) => self.driver.facts(r).and_then(|(app, f)| {
                    let area = f.frame?.into();
                    Some((self.driver.window(app)?, Place::Screen { area }))
                }),
                None => window.map(|w| {
                    let part = |k: &str| s[k].as_f64().unwrap_or(0.0) / 1000.0;
                    let area = [part("x"), part("y"), part("width"), part("height")].into();
                    (w, Place::Window { area })
                }),
            };
            let Some((window, place)) = at else {
                return Err(match s["ref"].as_str() {
                    Some(_) => format!("annotate.shapes[{i}]: the ref is not in the newest tree"),
                    None => "annotate: observe the app before drawing on it".into(),
                });
            };
            let items = s["items"].as_array().into_iter().flatten();
            drawn.push(Shape {
                kind,
                window,
                place,
                text: clean(s["text"].as_str().unwrap_or("")),
                items: items.filter_map(Value::as_str).map(clean).collect(),
            });
        }
        let kinds: Vec<&str> = shapes.iter().filter_map(|s| s["shape"].as_str()).collect();
        if !self.overlay.add(&kinds) {
            return Err(format!(
                "annotate: at most {MAX_ON_SCREEN} shapes on screen; clear some first"
            ));
        }
        self.shell.draw(clear, &drawn);
        Ok(())
    }

    /// Tells the shell where the turn is now.
    fn working(&mut self, app: &str) {
        let window = self.driver.window(app);
        self.shell.working(&shown(app), window);
    }

    /// The name of the frontmost app, for `observe` without an app.
    pub fn frontmost_app(&self) -> Option<String> {
        self.driver.app_name(&self.shell.frontmost()?)
    }

    /// The time left in this turn, or why it is over, in words for the person. The gate refuses
    /// every step of a turn that is over; the engine asks this so as to stop the model too.
    pub fn turn_left(&self) -> Result<Duration, String> {
        if self.denials >= DENIALS_TO_END_TURN {
            return Err("Stopped: you said no twice.".into());
        }
        if self.turn.aborted || self.stop.load(Ordering::SeqCst) {
            return Err("Stopped.".into());
        }
        if self.turn.actions >= MAX_ACTIONS {
            return Err(format!(
                "Stopped after {MAX_ACTIONS} actions, the most one request may take."
            ));
        }
        let limit = Duration::from_secs(MAX_IDLE_SECS.into());
        match limit.checked_sub(self.last_input.elapsed()) {
            Some(left) if !left.is_zero() => Ok(left),
            _ => Err(format!(
                "Stopped after {MAX_IDLE_SECS} seconds without anything from you."
            )),
        }
    }

    /// Reads an app, or the region under `root` (a ref from its newest tree), if the gate
    /// allows it. The app then counts as read for the caution rule.
    pub fn observe(&mut self, app: &str, root: Option<&str>) -> Result<Snapshot, StepResult> {
        let start = self.times.mark();
        let read = self.read_app(app, root, false);
        self.times.observe.push(self.times.since(start));
        read
    }

    /// `whole` is for the fast path: all of the tree, and the one read ahead if it is there.
    fn read_app(
        &mut self,
        app: &str,
        root: Option<&str>,
        whole: bool,
    ) -> Result<Snapshot, StepResult> {
        let start = self.times.mark();
        let target = self.app_target(app).ok_or_else(|| plain(Status::Invalid))?;
        let decision = self.decide(&READ, &target, false);
        self.times.gate.push(self.times.since(start));
        decision?;
        self.working(app);
        self.shell.progress(&format!("Reading {}", shown(app)));
        let ahead = self.ahead.take().filter(|a| whole && a.snap.app == app);
        let snap = match ahead {
            Some(a) => Ok(a.snap),
            None if whole => self.driver.whole(app),
            None => self.driver.snapshot(app, root),
        };
        let snap = snap.map_err(|e| match e {
            DriverError::Stale { .. } => plain(Status::Stale),
            DriverError::Failed { code, .. } if code == STOPPED => plain(Status::Aborted),
            DriverError::Failed { code, .. } => StepResult {
                error: Some(code),
                ..plain(Status::DriverError)
            },
        })?;
        self.working(app);
        self.read(&target.bundle_id);
        Ok(snap)
    }

    /// Runs up to 8 steps in order. Stops at the first step that is not executed, and after
    /// a tier 3 step, so a confirmation always describes the screen as it is.
    pub fn act(&mut self, steps: &[Request]) -> ActResult {
        if steps.is_empty() || steps.len() > MAX_STEPS {
            return ActResult {
                results: vec![plain(Status::Invalid)],
                tree: None,
            };
        }
        let (mut results, mut tree, mut last_app) = (Vec::new(), None, None);
        for r in steps {
            let (result, fresh, app) = self.told_step(r);
            let went = matches!(result.status, Status::Executed | Status::Previewed);
            let stop = !went || result.tier == 3;
            results.push(result);
            tree = fresh.or(tree);
            last_app = app.or(last_app);
            if stop {
                break;
            }
        }
        if tree.is_none()
            && let Some(app) = last_app
        {
            tree = self.driver.snapshot(&app, None).ok();
        }
        if let Some(t) = &tree {
            self.working(&t.app);
        }
        if let Some(t) = &tree
            && let Some((bundle, _)) = self.shell.identify(&t.app)
        {
            self.read(&bundle);
        }
        ActResult { results, tree }
    }

    /// One step, and its line in the request panel.
    fn told_step(&mut self, r: &Request) -> (StepResult, Option<Snapshot>, Option<String>) {
        let label = r.target.as_deref().and_then(|t| self.driver.facts(t));
        let label = label.map(|(_, f)| f.label.clone()).unwrap_or_default();
        let (result, fresh, app) = self.step(r);
        if let Some(line) = said(r, &label, app.as_deref(), result.status) {
            let start = self.times.mark();
            self.shell.progress(&line);
            self.times.feedback.push(self.times.since(start));
        }
        (result, fresh, app)
    }

    /// One step: its target from the screen, the gate, then the driver.
    /// Returns the result, a fresh tree if one was taken, and the app touched.
    fn step(&mut self, r: &Request) -> (StepResult, Option<Snapshot>, Option<String>) {
        let start = self.times.mark();
        // A ref not from its app's newest snapshot, or from an earlier turn, is stale.
        if r.target
            .as_ref()
            .is_some_and(|t| self.driver.facts(t).is_none())
        {
            return (plain(Status::Stale), None, None);
        }
        let Some((op, step, app)) = self.to_step(r) else {
            return (plain(Status::Invalid), None, None);
        };
        let target = match (&r.target, op) {
            (Some(t), _) => match self.driver.facts(t) {
                Some((app, f)) => {
                    let (app, f) = (app.to_string(), f.clone());
                    self.target(&app, Some(&f))
                }
                None => return (plain(Status::Stale), None, Some(app)),
            },
            (None, Op::Press) => {
                let focused = self.driver.focused(&app).map(|(_, f)| f.clone());
                self.target(&app, focused.as_ref())
            }
            (None, _) => self.app_target(&app),
        };
        let Some(mut target) = target else {
            return (plain(Status::Invalid), None, Some(app));
        };
        let facts = r.target.as_deref().and_then(|t| self.driver.facts(t));
        let facts = facts.map(|(_, f)| f.clone());
        // Typing into web content (D20). Rich text goes forward from the start; any other
        // web field is set in Background first and goes forward only if that did not work.
        let web_text = op == Op::Type && facts.as_ref().is_some_and(|f| f.in_web);
        target.forward = web_text && facts.is_some_and(|f| self.shell.is_rich_text(&app, &f));
        if let Some(note) = self.unworkable(op, &app, r.target.as_deref(), &target.bundle_id) {
            let refused = StepResult {
                note: Some(note),
                ..plain(Status::Invalid)
            };
            return (refused, None, Some(app));
        }
        let action = Action {
            op,
            text: r.text.clone(),
            key: r.key.clone(),
        };
        // What the step lands on: its target, or for a key the focused element.
        let focused = || self.driver.focused(&app).map(|(r, _)| r.to_string());
        let on = r.target.clone().or_else(focused);
        (self.on, self.reason) = (on.clone(), r.reason.as_deref().map(clean));
        let decision = self.decide(&action, &target, false);
        self.times.gate.push(self.times.since(start));
        let start = self.times.mark();
        let (tier, rule, confirmed) = match decision {
            Ok(d) => d,
            Err(refused) => return (refused, None, Some(app)),
        };
        self.working(&app);
        if self.dry_run {
            self.count();
            if let (Some(window), Some(area)) = self.place(&app) {
                self.shell.preview(window, area);
            }
            let previewed = StepResult {
                tier,
                rule,
                confirmed,
                ..plain(Status::Previewed)
            };
            return (previewed, None, Some(app));
        }
        if confirmed
            && matches!(op, Op::Press | Op::Type | Op::SetValue)
            && let Some(Err(e)) = on.map(|on| self.driver.unchanged(&on))
        {
            let (status, error, fresh) = match e {
                DriverError::Stale { fresh } => (Status::Stale, None, fresh),
                DriverError::Failed { code, .. } => (Status::DriverError, Some(code), None),
            };
            let changed = StepResult {
                tier,
                rule,
                confirmed,
                error,
                ..plain(status)
            };
            return (changed, fresh, Some(app));
        }
        // Background mode: no step may take the front. Activate is the one that means to.
        let started = Instant::now();
        let front = (op != Op::Activate)
            .then(|| self.shell.frontmost())
            .flatten();
        let outcome = match step {
            Some(Step::Type { target: t, text }) if web_text => {
                self.type_web(&action, &mut target, &app, &t, &text, confirmed)
            }
            Some(Step::Scroll { target, direction }) => Ok(self.scroll(&app, target, direction)),
            Some(s) => {
                let done = self.driver.act(&s);
                if op == Op::Launch && done.is_ok() {
                    self.open_window(&app, &target.bundle_id);
                }
                Ok(done)
            }
            None if self.shell.activate(&target.bundle_id) => Ok(Ok(())),
            None => Ok(Err(DriverError::Failed {
                code: NOT_ACTIVATED.into(),
                message: "could not bring the app forward".into(),
            })),
        };
        // Counted once it ran, so a second look by the gate sees the counts the first did.
        self.count();
        let note = front.and_then(|f| self.give_back_front(f, op, &target, started));
        self.times.driver.push(self.times.since(start));
        let code = match &outcome {
            Ok(Err(DriverError::Failed { code, .. })) => code.as_str(),
            _ => "",
        };
        if code == INPUT && note != Some("person_switched") {
            self.shell.pause(&format!(
                "You used the keyboard or pointer while ClickWing was typing in {}, so it \
                 stopped. Part of the text may be there.",
                shown(&app)
            ));
        }
        let done = |status, error| StepResult {
            status,
            tier,
            rule: rule.clone(),
            confirmed,
            error,
            note,
        };
        match outcome {
            Err(refused) => (refused, None, Some(app)),
            Ok(Ok(())) => (done(Status::Executed, None), None, Some(app)),
            Ok(Err(DriverError::Stale { fresh })) => (done(Status::Stale, None), fresh, Some(app)),
            Ok(Err(DriverError::Failed { code, .. })) if code == STOPPED => {
                (done(Status::Aborted, None), None, Some(app))
            }
            Ok(Err(DriverError::Failed { code, .. })) => {
                (done(Status::DriverError, Some(code)), None, Some(app))
            }
        }
    }

    /// The driver's own `scroll` moves three tenths of the whole page, and says that it failed
    /// when a web page moves a moment later, as they all do. So the shell sets the bar, after
    /// the same live check of the target; the driver is for what has no bar.
    fn scroll(&mut self, app: &str, target: String, direction: String) -> Result<(), DriverError> {
        let area = self.driver.live(&target)?;
        match self.shell.scroll(app, &area, &direction) {
            Some(true) => Ok(()),
            Some(false) => Err(DriverError::Failed {
                code: "ACTION_FAILED".into(),
                message: "nothing moved".into(),
            }),
            None => self.driver.act(&Step::Scroll { target, direction }),
        }
    }

    /// Where the current step's element is: its app's window, and its frame.
    fn place(&self, app: &str) -> (Option<u32>, Option<Area>) {
        let facts = self.on.as_deref().and_then(|on| self.driver.facts(on));
        let frame = facts.and_then(|(_, f)| f.frame).map(Area::from);
        (self.driver.window(app), frame)
    }

    /// An app started in Background may come up with no window, as TextEdit does. The shell asks
    /// it for one, as a click on its Dock icon would, and the front stays where it is.
    fn open_window(&mut self, app: &str, bundle_id: &str) {
        if self.driver.has_window(app) {
            return;
        }
        self.shell.open_window(bundle_id);
        let until = Instant::now() + Duration::from_secs(2);
        while !self.driver.has_window(app) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Typing into a web field. Unless it is rich text, the field's text plus the new text is
    /// set in Background and read back; if the driver refused it or it did not stick, the
    /// person is asked to bring the app forward and it is typed there. Err is the gate's
    /// refusal; confirmation, already given for this step, is not asked again.
    fn type_web(
        &mut self,
        a: &Action,
        t: &mut Target,
        app: &str,
        field: &str,
        text: &str,
        confirmed: bool,
    ) -> Result<Result<(), DriverError>, StepResult> {
        if !t.forward {
            match self.set_in_background(field, text) {
                Ok(true) => return Ok(Ok(())),
                Ok(false) => t.forward = true,
                Err(e) => return Ok(Err(e)),
            }
            self.decide(a, t, confirmed)?;
        }
        let typed = self.type_forward(app, field, text, &t.bundle_id);
        self.hands.unwatch();
        Ok(typed)
    }

    /// Ok(true) when the re-read shows the field's text plus the new text. Ok(false) when the
    /// field is as it was, so typing with the app in front may follow. A field changed to
    /// something else is an error: typing on top of it could double the text.
    fn set_in_background(&mut self, field: &str, text: &str) -> Result<bool, DriverError> {
        let before = self.driver.live_value(field)?.unwrap_or_default();
        let want = format!("{before}{text}");
        let set = Step::SetValue {
            target: field.into(),
            text: want.clone(),
        };
        match self.driver.act(&set) {
            Err(DriverError::Failed { code, .. }) if code == "ACTION_FAILED" => {}
            r => r?,
        }
        let after = self.driver.live_value(field)?.unwrap_or_default();
        if after == want {
            Ok(true)
        } else if after == before {
            Ok(false)
        } else {
            Err(DriverError::Failed {
                code: "VALUE_CHANGED".into(),
                message: "the field changed to something else".into(),
            })
        }
    }

    /// A step the driver would run but that cannot work as asked: refused before the gate,
    /// so the person is never asked about it.
    fn unworkable(
        &self,
        op: Op,
        app: &str,
        target: Option<&str>,
        bundle: &str,
    ) -> Option<&'static str> {
        let (_, f) = self.driver.facts(target?)?;
        match op {
            // The text would change but the page's input event never fires.
            Op::SetValue if f.in_web && self.shell.is_rich_text(app, f) => Some("rich_text"),
            // Focusing web content in Safari brings Safari to the front.
            Op::Focus if f.in_web && bundle.starts_with("com.apple.Safari") => Some("focus_web"),
            _ => None,
        }
    }

    /// Bring forward to type, once the person allowed it. Keys are sent only if the
    /// pre-typing check passes right before; the caller gives the front back either way.
    fn type_forward(
        &mut self,
        app: &str,
        target: &str,
        text: &str,
        bundle: &str,
    ) -> Result<(), DriverError> {
        let not = |code: &str, message: &str| DriverError::Failed {
            code: code.into(),
            message: message.into(),
        };
        let facts = self.driver.facts(target).map(|(_, f)| f.clone());
        let facts = facts.ok_or(DriverError::Stale { fresh: None })?;
        if !self.shell.bring_forward(app, &facts) {
            return Err(not("FORWARD", "could not bring the app forward"));
        }
        // From here to the last key, the person's own input ends the step.
        self.hands.watch();
        self.driver.act(&Step::Focus(target.into()))?;
        // The app is in front, its window is the key window and the field has focus. The
        // re-read inside `act` then checks the target itself just before the keys go.
        if self.shell.frontmost().as_deref() != Some(bundle) || !self.driver.ready_to_type(target) {
            return Err(not("NOT_READY", "the field was not ready for keys"));
        }
        let step = Step::TypeForward {
            target: target.into(),
            text: text.into(),
        };
        self.driver.act(&step)
    }

    /// If a step moved another app to the front, puts the one that was there back and logs
    /// it. After bringing forward to type, that is expected. A switch the person made stands,
    /// and the turn is paused.
    // ponytail: told apart by time and kind of input. A click in the person's own app while a
    // step takes the front counts as theirs: the turn pauses and says so. The app under each
    // click would settle it.
    fn give_back_front(
        &mut self,
        was: String,
        op: Op,
        target: &Target,
        started: Instant,
    ) -> Option<&'static str> {
        let forward = target.forward;
        let now = self.shell.frontmost();
        if now.as_deref() == Some(was.as_str()) {
            return forward.then_some("brought_forward");
        }
        let elsewhere = now.as_deref() != Some(target.bundle_id.as_str());
        if self.hands.switched_since(started) || elsewhere && self.hands.used_since(started) {
            self.log.write(
                json!({ "event": "person_switched", "step": format!("{op:?}"),
                "front_was": was, "front_became": now, "restored": false }),
            );
            let name = now.and_then(|n| self.driver.app_name(&n));
            self.shell.pause(&format!(
                "You switched to {}. ClickWing leaves you there, and waits before its next step.",
                shown(name.as_deref().unwrap_or("another app"))
            ));
            return Some("person_switched");
        }
        let restored = self.shell.activate(&was);
        let event = if forward {
            "brought_forward"
        } else {
            "focus_moved"
        };
        self.log.write(
            json!({ "event": event, "step": format!("{op:?}"), "front_was": was,
            "front_became": now, "restored": restored }),
        );
        Some(event)
    }

    /// The gate, and one line in the action log for what it decided.
    fn decide(
        &mut self,
        a: &Action,
        t: &Target,
        confirmed: bool,
    ) -> Result<(u8, Option<String>, bool), StepResult> {
        let d = self.ask_gate(a, t, confirmed);
        let (tier, rule, decision) = match &d {
            Ok((tier, rule, true)) => (*tier, rule, "confirmed"),
            Ok((tier, rule, false)) => (*tier, rule, "allowed"),
            Err(r) => (r.tier, &r.rule, r.status.as_str()),
        };
        let mut line = json!({ "bundle_id": t.bundle_id, "step": format!("{:?}", a.op),
            "tier": tier, "rule": rule, "decision": decision });
        if self.dry_run {
            line["dry_run"] = Value::Bool(true);
        }
        self.log.write(line);
        d
    }

    /// The gate, with consent and confirmation asked through the shell. Each answer is input
    /// from the person, so the turn clock starts again.
    /// Ok is (tier, rule, confirmed); Err is the refusal to return. `confirmed` is true when
    /// the person already confirmed this step, so it is not asked again.
    fn ask_gate(
        &mut self,
        a: &Action,
        t: &Target,
        confirmed: bool,
    ) -> Result<(u8, Option<String>, bool), StepResult> {
        loop {
            let start = Instant::now();
            if self.shell.hold() {
                self.last_input = Instant::now();
                self.times.waited += start.elapsed();
            }
            self.turn.aborted |= self.stop.load(Ordering::SeqCst);
            self.turn.idle_secs = self.last_input.elapsed().as_secs() as u32;
            let second_ago = Instant::now() - Duration::from_secs(1);
            self.recent.retain(|at| *at > second_ago);
            self.turn.actions_last_second = self.recent.len() as u32;
            match classify(a, t, &self.turn, &self.settings) {
                Decision::Refuse { status, rule } => {
                    let status = match status {
                        Refusal::Aborted => Status::Aborted,
                        Refusal::Limit => Status::Limit,
                        Refusal::Blocked => Status::Blocked,
                    };
                    return Err(StepResult {
                        status,
                        tier: if status == Status::Blocked { 4 } else { 0 },
                        rule: Some(rule),
                        confirmed: false,
                        error: None,
                        note: None,
                    });
                }
                Decision::AskConsent => {
                    let id = (t.bundle_id.clone(), t.team_id.clone());
                    match self.person(|shell| shell.consent(&t.app_name, &id.0, &id.1)) {
                        Consent::NotNow => return Err(self.denied(0, None)),
                        Consent::Session => {
                            let mut granted =
                                self.granted.lock().unwrap_or_else(|p| p.into_inner());
                            granted.push(id.clone());
                        }
                        Consent::Always => {}
                    }
                    self.settings.allowed.push(id);
                }
                Decision::AskForward => {
                    if !self.person(|shell| shell.allow_forward(&t.app_name)) {
                        return Err(self.denied(0, None));
                    }
                    self.turn.forward_apps.push(t.bundle_id.clone());
                }
                Decision::Allow { tier } => return Ok((tier, None, false)),
                Decision::Confirm {
                    rule,
                    sentence,
                    detail,
                } => {
                    if !confirmed {
                        let (window, target) = self.place(&t.app_name);
                        let about = Confirmation {
                            sentence,
                            detail,
                            reason: self.reason.clone(),
                            window,
                            target,
                        };
                        if !self.person(|shell| shell.confirm(&about)) {
                            return Err(self.denied(3, Some(rule)));
                        }
                    }
                    return Ok((3, Some(rule), true));
                }
            }
        }
    }

    /// A question to the person. The answer is input from them, so the turn clock starts again.
    fn person<T>(&mut self, ask: impl FnOnce(&mut S) -> T) -> T {
        let start = Instant::now();
        let answer = ask(&mut self.shell);
        self.times.waited += start.elapsed();
        self.last_input = Instant::now();
        answer
    }

    /// Two denials end the turn.
    fn denied(&mut self, tier: u8, rule: Option<String>) -> StepResult {
        self.denials += 1;
        if self.denials >= DENIALS_TO_END_TURN {
            self.turn.aborted = true;
        }
        StepResult {
            tier,
            rule,
            ..plain(Status::DeniedByUser)
        }
    }

    fn count(&mut self) {
        self.turn.actions += 1;
        self.recent.push_back(Instant::now());
    }

    fn read(&mut self, bundle_id: &str) {
        if !self.turn.read_apps.iter().any(|b| b == bundle_id) {
            self.turn.read_apps.push(bundle_id.to_string());
        }
    }

    fn app_target(&self, app: &str) -> Option<Target> {
        self.target(app, None)
    }

    /// Target facts from the screen and the shell; nothing from the model but the app's name.
    fn target(&self, app: &str, f: Option<&Facts>) -> Option<Target> {
        let (bundle_id, team_id) = self.shell.identify(app)?;
        let mut t = Target {
            bundle_id,
            team_id,
            app_name: app.to_string(),
            ..Target::default()
        };
        if let Some(f) = f {
            t.window = f.window_title.clone();
            t.role = f.role.clone();
            t.label = f.label.clone();
            t.secure = f.secure;
            let button = self.shell.default_button(app, f);
            t.in_dialog = f.in_dialog || button != DefaultButton::No;
            t.default_button = button == DefaultButton::This;
            // ponytail: no address bar detection yet; Return there falls back to C-RETURN.
            t.value = f.value.clone();
        }
        Some(t)
    }

    /// The op, the driver step (None for `activate`, which the shell runs) and the app.
    fn to_step(&self, r: &Request) -> Option<(Op, Option<Step>, String)> {
        let op = r.op?;
        let t = || r.target.clone();
        let text = || r.text.clone();
        let app = match &r.target {
            Some(t) => self.driver.facts(t).map(|(a, _)| a.to_string()),
            None => r.app.clone(),
        };
        let app = app.or_else(|| r.app.clone())?;
        let step = match op {
            Op::Observe => return None,
            Op::Activate => None,
            Op::Click => Some(Step::Click(t()?)),
            Op::DoubleClick => Some(Step::DoubleClick(t()?)),
            Op::RightClick => Some(Step::RightClick(t()?)),
            Op::Toggle => Some(Step::Toggle(t()?)),
            Op::Expand => Some(Step::Expand(t()?)),
            Op::Collapse => Some(Step::Collapse(t()?)),
            Op::Focus => Some(Step::Focus(t()?)),
            Op::Type => Some(Step::Type {
                target: t()?,
                text: text()?,
            }),
            Op::SetValue => Some(Step::SetValue {
                target: t()?,
                text: text()?,
            }),
            Op::Select => Some(Step::Select {
                target: t()?,
                option: text()?,
            }),
            Op::Scroll => Some(Step::Scroll {
                target: t()?,
                direction: r.direction.clone()?,
            }),
            Op::Press => Some(Step::Press {
                app: app.clone(),
                key: r.key.clone()?,
            }),
            Op::Launch => Some(Step::Launch(app.clone())),
            Op::Wait => Some(Step::Wait {
                app: app.clone(),
                text: text()?,
            }),
        };
        Some((op, step, app))
    }
}

/// Text from the model or the screen without control or bidi characters.
fn clean(text: &str) -> String {
    let keep = |c: &char| !c.is_control() && !is_format(*c);
    text.chars().filter(keep).collect()
}

/// Text from the screen or the model, for one line in the request panel: no control or bidi
/// characters, and short.
fn shown(text: &str) -> String {
    let clean = clean(text);
    let mut short: String = clean.chars().take(40).collect();
    if clean.chars().count() > 40 {
        short.push('…');
    }
    short
}

/// What the request panel says about a step. Never the text that was typed.
fn said(r: &Request, label: &str, app: Option<&str>, status: Status) -> Option<String> {
    let app = shown(app.or(r.app.as_deref()).unwrap_or("the app"));
    let label = shown(label);
    let what = if label.trim().is_empty() {
        &app
    } else {
        &label
    };
    let (did, would) = match r.op? {
        Op::Click | Op::DoubleClick | Op::RightClick => ("Clicked", "click"),
        Op::Type | Op::SetValue => ("Typed in", "type in"),
        Op::Press => ("Pressed a key in", "press a key in"),
        Op::Scroll => ("Scrolled", "scroll"),
        Op::Select => ("Chose an option in", "choose an option in"),
        Op::Toggle => ("Switched", "switch"),
        Op::Expand | Op::Launch => ("Opened", "open"),
        Op::Collapse => ("Closed", "close"),
        Op::Focus => ("Moved to", "move to"),
        Op::Activate => ("Switched to", "switch to"),
        Op::Wait => ("Waited for", "wait for"),
        Op::Observe => return None,
    };
    Some(match status {
        Status::Executed => format!("{did} {what}"),
        Status::Previewed => format!("Would {would} {what}"),
        Status::DeniedByUser => format!("Not allowed: {would} {what}"),
        Status::Blocked => format!("Blocked: {would} {what}"),
        Status::DriverError => format!("Could not {would} {what}"),
        Status::Stale => format!("{app} changed, reading it again"),
        Status::Aborted | Status::Limit | Status::Invalid => return None,
    })
}

fn plain(status: Status) -> StepResult {
    StepResult {
        status,
        tier: 0,
        rule: None,
        confirmed: false,
        error: None,
        note: None,
    }
}

#[cfg(test)]
mod tests;
