use super::*;
use crate::session::{Confirmation, Consent, DefaultButton, Facts};

#[derive(Clone)]
struct Nobody;

impl Shell for Nobody {
    fn identify(&self, _: &str) -> Option<(String, String)> {
        None
    }
    fn consent(&mut self, _: &str, _: &str, _: &str) -> Consent {
        Consent::NotNow
    }
    fn confirm(&mut self, _: &Confirmation) -> bool {
        false
    }
    fn default_button(&self, _: &str, _: &Facts) -> DefaultButton {
        DefaultButton::This
    }
    fn activate(&mut self, _: &str) -> bool {
        false
    }
    fn is_rich_text(&self, _: &str, _: &Facts) -> bool {
        true
    }
    fn frontmost(&self) -> Option<String> {
        None
    }
    fn allow_forward(&mut self, _: &str) -> bool {
        false
    }
    fn bring_forward(&mut self, _: &str, _: &Facts) -> bool {
        false
    }
    fn ask(&mut self, _: &str, _: &[String]) -> Option<String> {
        None
    }
}

#[test]
fn an_engine_that_cannot_run_says_why_and_the_working_folder_is_emptied() {
    let dir = std::env::temp_dir().join(format!("clickwing-app-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir); // a reused PID must not find an old folder
    let paths = || Paths {
        support: dir.join("support"),
        logs: dir.join("logs"),
        helpers: dir.join("helpers"),
    };
    let left = dir.join("support/run/driver");
    fs::create_dir_all(&left).unwrap();
    let app = App::new(paths(), String::new(), Nobody).unwrap();
    assert!(!left.exists(), "left by a crash, removed at launch");
    assert!(!app.settings_refused());

    let mut settings = AppSettings::default();
    let mut why = |change: fn(&mut AppSettings)| {
        change(&mut settings);
        *lock(&app.settings) = settings.clone();
        app.run_turn("hello").unwrap_err()
    };
    // The trusted panel's answers go to the action log from the app's own thread.
    app.log_answer(
        "confirm",
        "do_it",
        "process",
        Some(7),
        Some("a.b"),
        "refused",
    );
    assert!(!dir.join("logs/actions.jsonl").exists(), "no turn yet");
    lock(&app.log).path = Some(dir.join("logs/actions.jsonl"));
    app.log_answer(
        "confirm",
        "do_it",
        "process",
        Some(7),
        Some("a.b"),
        "refused",
    );
    let line = fs::read_to_string(dir.join("logs/actions.jsonl")).unwrap();
    for part in [
        r#""panel":"confirm""#,
        r#""button":"do_it""#,
        r#""source_pid":7"#,
        r#""source_bundle_id":"a.b""#,
        r#""outcome":"refused""#,
        r#""ts":"#,
    ] {
        assert!(line.contains(part), "{line}");
    }

    // A stop is written once, with the route that came first.
    app.stop("escape");
    app.stop("menu");
    let log = fs::read_to_string(dir.join("logs/actions.jsonl")).unwrap();
    assert!(log.contains(r#""event":"stopped""#) && log.contains(r#""by":"escape""#));
    assert!(!log.contains("menu"), "{log}");

    let off = why(|s| s.engine = EngineId::LmStudio);
    assert!(off.contains("Local models are off"), "{off}");
    let model = why(|s| s.local_models = true);
    assert!(model.contains("Choose a model"), "{model}");
    let address = why(|s| s.engine = EngineId::Compatible);
    assert!(address.contains("server's address"), "{address}");
    let off = why(|s| {
        s.local_models = false;
        s.compatible_url = "http://localhost:9/v1".into();
    });
    assert!(off.contains("Local models are off"), "{off}");

    // A plain-text server elsewhere is refused before anything is signed or saved.
    settings.compatible_url = "http://example.com/v1".into();
    assert!(app.save_settings(settings).is_err());
    assert!(!dir.join("support/settings.json").exists());

    // AT-18: a file this ClickWing did not sign gives the defaults, and says so.
    fs::write(
        dir.join("support/settings.json"),
        r#"{"settings":"{\"caution_rule\":false}","hmac":"00"}"#,
    )
    .unwrap();
    let app = App::new(paths(), String::new(), Nobody).unwrap();
    assert!(app.settings_refused() && app.settings() == AppSettings::default());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_gate_gets_the_persons_apps_and_the_engine_its_model() {
    let entry = |id: &str| settings::AppEntry {
        name: id.into(),
        bundle_id: id.into(),
        team_id: "T".into(),
    };
    let mut s = AppSettings {
        allowed: vec![entry("a")],
        protected: vec![entry("p")],
        ..AppSettings::default()
    };
    let r = rules(&s);
    assert_eq!(r.allowed, [("a".to_string(), "T".to_string())]);
    assert_eq!(r.protected, ["p"]);
    assert!(r.caution_rule);
    assert_eq!(choice(&s).model, "sonnet");
    s.engine = EngineId::Ollama;
    s.models.insert("ollama".into(), " m ".into());
    let cfg = api_config(&choice(&s)).unwrap();
    assert_eq!((cfg.model.as_str(), cfg.think), ("m", false));
    assert_eq!(cfg.api, Api::Ollama { num_ctx: 32_768 });
    assert!(on_this_mac(&s));
}
