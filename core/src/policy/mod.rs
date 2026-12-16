//! The policy gate (spec: Policy gate): `classify(action, target, turn, settings) -> Decision`.
//!
//! Pure: no I/O, no clock. The rules are the TOML files in `policy/`, built into the binary, and
//! every decision that a rule makes names that rule's ID for the action log. The checks run in
//! the spec's order: aborted or over a limit, blocked, consent, bringing forward, confirmation. Step 5, the
//! re-read of the target, belongs to the driver wrapper; step 6 is the caller's.
//!
//! The tier comes from facts about the real target and never from the model's wording; a
//! model's stated reason is not an input here.

use std::collections::BTreeSet;
use std::sync::LazyLock;
use toml::{Table, Value};
use unicode_normalization::UnicodeNormalization;

pub(crate) const MAX_ACTIONS: u32 = 40;
pub(crate) const MAX_IDLE_SECS: u32 = 120;
const MAX_PER_SECOND: u32 = 10;

static CONSEQUENTIAL: LazyLock<Table> =
    LazyLock::new(|| load(include_str!("../../../policy/consequential.toml")));
static SHORTCUTS: LazyLock<Table> =
    LazyLock::new(|| load(include_str!("../../../policy/shortcuts.toml")));
static PROTECTED: LazyLock<Table> =
    LazyLock::new(|| load(include_str!("../../../policy/protected.toml")));
/// ClickWing's own bundle ID, from its one spelling in `App.xcconfig`.
pub(crate) static SELF_BUNDLE_ID: LazyLock<&str> = LazyLock::new(|| {
    let xcconfig = include_str!("../../../App.xcconfig");
    let line = xcconfig.lines().find_map(|l| l.strip_prefix("BUNDLE_ID"));
    line.and_then(|l| l.trim().strip_prefix('='))
        .expect("BUNDLE_ID in App.xcconfig")
        .trim()
});

/// The step kinds the gate knows: the tool contract's `act` ops, plus `observe` and the fast
/// path's `activate` (bring an app forward because the person asked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Observe,
    Click,
    DoubleClick,
    RightClick,
    Type,
    SetValue,
    Press,
    Scroll,
    Select,
    Toggle,
    Expand,
    Collapse,
    Focus,
    Launch,
    Wait,
    Activate,
}

impl Op {
    /// The contract's name for an `act` op, such as `double_click`.
    pub fn parse(name: &str) -> Option<Op> {
        Some(match name {
            "click" => Op::Click,
            "double_click" => Op::DoubleClick,
            "right_click" => Op::RightClick,
            "type" => Op::Type,
            "set_value" => Op::SetValue,
            "press" => Op::Press,
            "scroll" => Op::Scroll,
            "select" => Op::Select,
            "toggle" => Op::Toggle,
            "expand" => Op::Expand,
            "collapse" => Op::Collapse,
            "focus" => Op::Focus,
            "launch" => Op::Launch,
            "wait" => Op::Wait,
            _ => return None,
        })
    }
}

/// A key or chord the driver may be sent: modifiers and one known key (spec: Commands, Keys).
pub fn key_allowed(chord: &str) -> bool {
    let named = [
        "return",
        "escape",
        "tab",
        "space",
        "delete",
        "forwarddelete",
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "pageup",
        "pagedown",
        "page_up",
        "page_down",
    ];
    let parts = chord.to_lowercase();
    let keys = parts.split('+').map(str::trim).filter(|p| {
        let mods = [
            "cmd", "lcmd", "rcmd", "command", "ctrl", "lctrl", "rctrl", "control",
        ];
        let more = [
            "alt", "lalt", "ralt", "opt", "lopt", "ropt", "option", "shift", "lshift",
        ];
        !mods.contains(p) && !more.contains(p) && *p != "rshift"
    });
    let keys: Vec<&str> = keys.collect();
    let (_, key) = combo(chord);
    let f_key = key
        .strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=20).contains(&n));
    let one_char = key.chars().count() == 1
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ",./;'[]-=`\\".contains(c));
    keys.len() == 1 && (named.contains(&key.as_str()) || f_key || one_char)
}

#[derive(Debug)]
pub struct Action {
    pub op: Op,
    /// Text to type or set, or the option to choose.
    pub text: Option<String>,
    /// The key or chord for `press`, such as `cmd+s`.
    pub key: Option<String>,
}

/// Facts about the real target, read from the screen by the core, never taken from the model.
#[derive(Debug, Default)]
pub struct Target {
    pub bundle_id: String,
    /// The signing team. Consent is stored against bundle ID and team together.
    pub team_id: String,
    pub app_name: String,
    pub window: String,
    pub role: String,
    pub label: String,
    pub secure: bool,
    /// Inside a sheet, dialog or alert, or a window that has a default button: Return presses it.
    pub in_dialog: bool,
    /// The default button of its window or sheet, from `TargetProbe`.
    pub default_button: bool,
    /// A browser's address bar.
    pub address_bar: bool,
    /// The field's current text: the address in an address bar, the line in a terminal.
    pub value: Option<String>,
    /// Typing here needs the app brought to the front: the field cannot take typing in
    /// Background mode. The core decides; the model never sees it.
    pub forward: bool,
}

#[derive(Debug, Default)]
pub struct Turn {
    pub aborted: bool,
    /// Actions already run in this turn.
    pub actions: u32,
    /// Seconds since the person last gave input.
    pub idle_secs: u32,
    /// Actions run in the last second.
    pub actions_last_second: u32,
    /// Bundle IDs of the apps read in this turn, for the caution rule.
    pub read_apps: Vec<String>,
    /// Bundle IDs of the apps the person let ClickWing bring forward to type, this turn.
    pub forward_apps: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Settings {
    /// (bundle ID, signing team) of each app the person allowed, this session or always.
    pub allowed: Vec<(String, String)>,
    /// Apps the person added to the protected list.
    pub protected: Vec<String>,
    pub caution_rule: bool,
    /// CLICKWING_TEST_ONLY: extra (kind, bundle ID) pairs from `fixture/policy-overlay.toml`,
    /// so FixtureApp can stand in for a browser. Only `clickwing-cli` turns the feature on.
    #[cfg(feature = "test-overlay")]
    pub test_kinds: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Aborted,
    Limit,
    Blocked,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Refuse {
        status: Refusal,
        rule: String,
    },
    /// Ask the person: Not now, This session or Always. Declined means `denied_by_user`.
    AskConsent,
    /// Ask the person to let ClickWing bring the app to the front to type, for this turn.
    /// Declined means `denied_by_user`.
    AskForward,
    Allow {
        tier: u8,
    },
    /// Tier 3. The sentence is the gate's own, from target facts, for the confirmation panel.
    /// The detail is what would be typed, chosen or run, in full.
    Confirm {
        rule: String,
        sentence: String,
        detail: Option<String>,
    },
}

pub fn classify(a: &Action, t: &Target, turn: &Turn, s: &Settings) -> Decision {
    let op = a.op;
    // 1. Aborted, or over a limit. Reading is not an action, so only the clock limits it.
    if turn.aborted {
        return refuse(Refusal::Aborted, "L-ABORT");
    }
    if turn.idle_secs >= MAX_IDLE_SECS {
        return refuse(Refusal::Limit, "L-IDLE");
    }
    if op != Op::Observe && turn.actions >= MAX_ACTIONS {
        return refuse(Refusal::Limit, "L-ACTIONS");
    }
    if op != Op::Observe && turn.actions_last_second >= MAX_PER_SECOND {
        return refuse(Refusal::Limit, "L-RATE");
    }
    // 2. Blocked.
    if let Some(rule) = blocked(op, a, t, s) {
        return refuse(Refusal::Blocked, &rule);
    }
    // 3. Consent for this app, from this signing team.
    if !s
        .allowed
        .iter()
        .any(|(b, team)| *b == t.bundle_id && *team == t.team_id)
    {
        return Decision::AskConsent;
    }
    // 4. Typing that needs the app in front: the person allows it, per app, per turn.
    if op == Op::Type && t.forward && !turn.forward_apps.contains(&t.bundle_id) {
        return Decision::AskForward;
    }
    // 5. Tier 3 needs confirmation.
    match tier(op, a, t, turn, s) {
        (3, Some(rule)) => {
            let (sentence, detail) = sentence(op, a, t);
            Decision::Confirm {
                rule,
                sentence,
                detail,
            }
        }
        (tier, _) => Decision::Allow { tier },
    }
}

fn blocked(op: Op, a: &Action, t: &Target, s: &Settings) -> Option<String> {
    let p = &*PROTECTED;
    let app = t.bundle_id.as_str();
    if app == *SELF_BUNDLE_ID {
        return Some(id(p, "self"));
    }
    if listed(at(p, "protected_apps", "apps"), app) || s.protected.iter().any(|x| x == app) {
        return Some(id(p, "protected_apps"));
    }
    if listed(at(p, "system_dialogs", "apps"), app) {
        return Some(id(p, "system_dialogs"));
    }
    if at(p, "settings_panes", "bundle_id").as_str() == Some(app)
        && listed(at(p, "settings_panes", "windows"), &t.window)
    {
        return Some(id(p, "settings_panes"));
    }
    let types = match op {
        Op::Type | Op::SetValue | Op::Select => true,
        Op::Press => !is_navigation(&combo(a.key.as_deref().unwrap_or(""))),
        _ => false,
    };
    (t.secure && types).then(|| id(p, "secure_field"))
}

/// The tier, and the rule that raised it to 3.
fn tier(op: Op, a: &Action, t: &Target, turn: &Turn, s: &Settings) -> (u8, Option<String>) {
    let c = &*CONSEQUENTIAL;
    let kind = |app: &str, k: &str| listed(at(c, "apps", k), app) || test_kind(s, app, k);
    let raised = |section: &str| (3, Some(id(c, section)));
    let key = combo(a.key.as_deref().unwrap_or(""));
    let base = match op {
        Op::Observe => return (0, None),
        Op::Scroll | Op::Focus | Op::Expand | Op::Collapse | Op::RightClick | Op::Wait => 1,
        Op::Launch | Op::Activate => 1,
        Op::Press if is_navigation(&key) => 1,
        _ => 2,
    };
    let app = t.bundle_id.as_str();
    let line_break = a.text.as_deref().is_some_and(|x| x.contains(['\n', '\r']));
    let returns = match op {
        Op::Press => key.1 == "return",
        Op::Type | Op::SetValue => line_break,
        _ => false,
    };
    if returns {
        if kind(app, "terminal") {
            return raised("terminal");
        }
        if t.in_dialog {
            return raised("default_button");
        }
        if t.address_bar && kind(app, "browser") {
            let address = t.value.as_deref().unwrap_or("");
            let max = at(c, "address_bar", "max_length").as_integer().unwrap_or(0) as usize;
            let risky = address.contains(['?', '#']) || address.chars().count() > max;
            return if risky {
                raised("address_bar")
            } else {
                (1, None)
            };
        }
        let text_field = matches!(
            t.role.as_str(),
            "textfield" | "textarea" | "searchfield" | "combobox"
        );
        if kind(app, "mail") || kind(app, "messaging") || (kind(app, "browser") && text_field) {
            return raised("return_key");
        }
    }
    if op == Op::Press && is_shortcut(&key) {
        return (3, Some(id_top(&SHORTCUTS)));
    }
    // A click, or a key that presses the focused control.
    let presses = matches!(op, Op::Click | Op::DoubleClick | Op::Select | Op::Toggle)
        || (op == Op::Press && matches!(key.1.as_str(), "return" | "space"));
    if presses && t.default_button {
        return raised("default_button");
    }
    let option = if op == Op::Select {
        a.text.as_deref()
    } else {
        None
    };
    if presses && (label_matches(&t.label) || option.is_some_and(label_matches)) {
        return raised("label");
    }
    if base == 2 && at(c, "system_settings", "bundle_id").as_str() == Some(app) {
        return raised("system_settings");
    }
    let untrusted = |r: &String| ["browser", "mail", "messaging"].iter().any(|k| kind(r, k));
    if base == 2 && s.caution_rule && turn.read_apps.iter().any(|r| r != app && untrusted(r)) {
        return raised("caution");
    }
    (base, None)
}

#[cfg(feature = "test-overlay")]
fn test_kind(s: &Settings, app: &str, kind: &str) -> bool {
    s.test_kinds.iter().any(|(k, b)| k == kind && b == app)
}

#[cfg(not(feature = "test-overlay"))]
fn test_kind(_: &Settings, _: &str, _: &str) -> bool {
    false
}

/// The confirmation sentence, from target facts: "Click button Send in Mail, window Inbox". With
/// it, in full, the text to be typed, the option to be chosen or the line a terminal would run.
fn sentence(op: Op, a: &Action, t: &Target) -> (String, Option<String>) {
    let what = format!("{} {}", role_name(&t.role), brief(&t.label));
    let what = what.trim().to_string();
    let window = if t.window.is_empty() {
        String::new()
    } else {
        format!(", window {}", brief(&t.window))
    };
    let place = format!("in {}{window}", brief(&t.app_name));
    let s = match op {
        Op::Type => format!("Type this in {what} {place}"),
        Op::SetValue => format!("Set {what} to this {place}"),
        Op::Select => format!("Choose this in {what} {place}"),
        Op::Press => format!("Press {} {place}", a.key.as_deref().unwrap_or("")),
        Op::Click => format!("Click {what} {place}"),
        Op::DoubleClick => format!("Double-click {what} {place}"),
        Op::Toggle => format!("Switch {what} {place}"),
        _ => format!("Use {what} {place}"),
    };
    let text = a.text.as_deref().unwrap_or("");
    let runs = match op {
        Op::Press => combo(a.key.as_deref().unwrap_or("")).1 == "return",
        Op::Type | Op::SetValue => text.contains(['\n', '\r']),
        _ => false,
    };
    if runs && listed(at(&CONSEQUENTIAL, "apps", "terminal"), &t.bundle_id) {
        // A terminal's text is all it shows; what runs is its last line, prompt included.
        let mut lines = t.value.as_deref().unwrap_or("").lines().rev();
        let last = lines.find(|l| !l.trim().is_empty());
        let line = format!("{}{text}", last.unwrap_or(""));
        return match line.trim() {
            "" => (
                format!("{s}. It runs a line that ClickWing cannot read"),
                None,
            ),
            line => (format!("{s}. It runs this line"), Some(visible(line))),
        };
    }
    (s, (!text.is_empty()).then(|| visible(text)))
}

/// The driver's name for a role, as a person would say it.
fn role_name(role: &str) -> &str {
    match role {
        "textfield" => "text field",
        "textarea" => "text area",
        "searchfield" => "search field",
        "combobox" => "combo box",
        "popupbutton" => "pop-up menu",
        "menuitem" => "menu item",
        "radiobutton" => "radio button",
        other => other,
    }
}

/// A name from the screen, for the sentence: one line, and not so long that it pushes the rest
/// of the panel away. The middle is what goes, so a word at either end is still seen.
fn brief(name: &str) -> String {
    let name = visible(name);
    let words: Vec<&str> = name.split_whitespace().collect();
    let chars: Vec<char> = words.join(" ").chars().collect();
    if chars.len() <= 120 {
        return chars.into_iter().collect();
    }
    let (head, tail) = (&chars[..80], &chars[chars.len() - 39..]);
    head.iter().chain(&['…']).chain(tail).collect()
}

/// Text with nothing hidden in it: characters that do not show, or that change the direction of
/// the text, appear by their code. The two joiners stay: emoji and some scripts need them.
fn visible(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\n' | '\t' | '\u{200C}' | '\u{200D}' => c.to_string(),
            c if c.is_control() || is_format(c) => format!("⟨U+{:04X}⟩", c as u32),
            c => c.to_string(),
        })
        .collect()
}

/// Whole-word match against the consequential word list, on normalised text. A label with a
/// right-to-left override is also read as it is displayed, so `\u{202E}eteleD` is "Delete".
fn label_matches(label: &str) -> bool {
    let shown = [words(label), words(&displayed(label))];
    strs(at(&CONSEQUENTIAL, "label", "words")).any(|entry| {
        let entry = words(entry);
        let found = |l: &Vec<String>| l.windows(entry.len()).any(|w| w == entry.as_slice());
        !entry.is_empty() && shown.iter().any(found)
    })
}

/// The words of a label after normalising it: Unicode NFKC, format characters (category Cf,
/// bidi controls and zero-width characters among them) removed, Cyrillic and Greek letters
/// that look Latin mapped to Latin, then lower case. Splitting on everything that is not a
/// letter or digit also collapses white space.
fn words(text: &str) -> Vec<String> {
    let clean: String = text
        .nfkc()
        .filter(|c| !is_format(*c))
        .map(latin_lookalike)
        .flat_map(char::to_lowercase)
        .collect();
    let split = clean.split(|c: char| !c.is_alphanumeric());
    split
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// The text inside a right-to-left override (U+202E up to U+202C or the end), reversed, as it
/// appears on screen. Everything else is unchanged.
fn displayed(text: &str) -> String {
    let (mut out, mut run, mut reversing) = (String::new(), Vec::new(), false);
    for c in text.chars() {
        match c {
            '\u{202E}' => reversing = true,
            '\u{202C}' if reversing => {
                out.extend(run.drain(..).rev());
                reversing = false;
            }
            c if reversing => run.push(c),
            c => out.push(c),
        }
    }
    out.extend(run.into_iter().rev());
    out
}

/// Unicode general category Cf (format), as of Unicode 16.
pub(crate) fn is_format(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2 | 0x180E
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF
        | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3
        | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// Cyrillic and Greek letters that are drawn like Latin ones. Hand-written and short: it covers
/// the letters of the consequential words, not every confusable in Unicode.
fn latin_lookalike(c: char) -> char {
    match c {
        // Cyrillic capitals, then small letters.
        'А' => 'A',
        'В' => 'B',
        'Е' => 'E',
        'Ѕ' => 'S',
        'І' => 'I',
        'Ј' => 'J',
        'К' => 'K',
        'М' => 'M',
        'Н' => 'H',
        'О' => 'O',
        'Р' => 'P',
        'С' => 'C',
        'Т' => 'T',
        'У' => 'Y',
        'Х' => 'X',
        'Ү' => 'Y',
        'Ԁ' => 'D',
        'Ԛ' => 'Q',
        'Ԝ' => 'W',
        'а' => 'a',
        'е' => 'e',
        'ѕ' => 's',
        'і' => 'i',
        'ј' => 'j',
        'о' => 'o',
        'р' => 'p',
        'с' => 'c',
        'у' => 'y',
        'х' => 'x',
        'ԁ' => 'd',
        'һ' => 'h',
        'ԛ' => 'q',
        'ԝ' => 'w',
        'ӏ' => 'l',
        'ү' => 'y',
        // Greek capitals, then small letters.
        'Α' => 'A',
        'Β' => 'B',
        'Ε' => 'E',
        'Ζ' => 'Z',
        'Η' => 'H',
        'Ι' => 'I',
        'Κ' => 'K',
        'Μ' => 'M',
        'Ν' => 'N',
        'Ο' => 'O',
        'Ρ' => 'P',
        'Τ' => 'T',
        'Υ' => 'Y',
        'Χ' => 'X',
        'ο' => 'o',
        'ν' => 'v',
        'ρ' => 'p',
        'ι' => 'i',
        'α' => 'a',
        'κ' => 'k',
        'τ' => 't',
        'υ' => 'u',
        c => c,
    }
}

/// A key chord as (modifiers, key), with aliases and sides folded: `lcmd+Enter` is
/// ({"cmd"}, "return").
fn combo(chord: &str) -> (BTreeSet<&'static str>, String) {
    let mut mods = BTreeSet::new();
    let mut key = String::new();
    for part in chord.to_lowercase().split('+').map(str::trim) {
        match part {
            "cmd" | "lcmd" | "rcmd" | "command" => mods.insert("cmd"),
            "ctrl" | "lctrl" | "rctrl" | "control" => mods.insert("ctrl"),
            "alt" | "lalt" | "ralt" | "opt" | "lopt" | "ropt" | "option" => mods.insert("alt"),
            "shift" | "lshift" | "rshift" => mods.insert("shift"),
            "enter" => {
                key = "return".into();
                true
            }
            "esc" => {
                key = "escape".into();
                true
            }
            "backspace" => {
                key = "delete".into();
                true
            }
            other => {
                key = other.into();
                true
            }
        };
    }
    (mods, key)
}

/// Moving around without changing anything: arrows, Tab, Escape, paging, with Shift at most.
fn is_navigation((mods, key): &(BTreeSet<&'static str>, String)) -> bool {
    let nav = [
        "escape",
        "tab",
        "up",
        "down",
        "left",
        "right",
        "pageup",
        "pagedown",
        "page_up",
        "page_down",
        "home",
        "end",
    ];
    mods.iter().all(|m| *m == "shift") && nav.contains(&key.as_str())
}

fn is_shortcut(key: &(BTreeSet<&'static str>, String)) -> bool {
    strs(SHORTCUTS.get("combos").expect("combos in shortcuts.toml")).any(|c| combo(c) == *key)
}

fn refuse(status: Refusal, rule: &str) -> Decision {
    Decision::Refuse {
        status,
        rule: rule.to_string(),
    }
}

fn load(text: &str) -> Table {
    text.parse()
        .expect("the policy files parse; the cases in policy/cases.toml load them")
}

fn at<'a>(t: &'a Table, section: &str, key: &str) -> &'a Value {
    t.get(section)
        .and_then(|s| s.get(key))
        .unwrap_or_else(|| panic!("{section}.{key} in policy"))
}

fn id(t: &Table, section: &str) -> String {
    at(t, section, "id")
        .as_str()
        .expect("rule ids are strings")
        .to_string()
}

fn id_top(t: &Table) -> String {
    t.get("id")
        .and_then(Value::as_str)
        .expect("id in shortcuts.toml")
        .to_string()
}

fn strs(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}

fn listed(v: &Value, wanted: &str) -> bool {
    strs(v).any(|x| x == wanted)
}

#[cfg(test)]
mod tests;
