use super::*;

const CASES: &str = include_str!("../../../policy/cases.toml");
const FIELDS: &[&str] = &[
    "name",
    "op",
    "app",
    "key",
    "text",
    "role",
    "label",
    "window",
    "app_name",
    "value",
    "secure",
    "in_dialog",
    "default_button",
    "address_bar",
    "forward",
    "aborted",
    "actions",
    "idle",
    "rate",
    "read",
    "forward_allowed",
    "allowed",
    "team",
    "caution",
    "protected",
    "expect",
    "tier",
    "rule",
    "sentence",
    "detail",
];

fn cases() -> Vec<Table> {
    let all: Table = CASES.parse().expect("policy/cases.toml parses");
    let list = all["case"].as_array().expect("[[case]] entries");
    list.iter()
        .map(|c| c.as_table().expect("a case is a table").clone())
        .collect()
}

fn op(name: &str) -> Op {
    match name {
        "observe" => Op::Observe,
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
        "activate" => Op::Activate,
        other => panic!("unknown op {other:?} in policy/cases.toml"),
    }
}

/// Runs one case; `Err` says what came out instead.
fn run(c: &Table) -> Result<(), String> {
    let text = |k: &str| c.get(k).and_then(Value::as_str).map(str::to_string);
    let s = |k: &str| text(k).unwrap_or_default();
    let flag = |k: &str, default: bool| c.get(k).and_then(Value::as_bool).unwrap_or(default);
    let n = |k: &str| c.get(k).and_then(Value::as_integer).unwrap_or(0) as u32;
    let list = |k: &str| {
        c.get(k)
            .map(|v| strs(v).map(str::to_string).collect())
            .unwrap_or_default()
    };
    if let Some(unknown) = c.keys().find(|k| !FIELDS.contains(&k.as_str())) {
        return Err(format!("unknown field {unknown:?}"));
    }
    let app = if s("app") == "$SELF" {
        SELF_BUNDLE_ID.to_string()
    } else {
        s("app")
    };
    let action = Action {
        op: op(&s("op")),
        text: text("text"),
        key: text("key"),
    };
    let target = Target {
        bundle_id: app.clone(),
        team_id: text("team").unwrap_or_else(|| "TEAM".into()),
        app_name: text("app_name").unwrap_or_else(|| app.clone()),
        window: s("window"),
        role: s("role"),
        label: s("label"),
        secure: flag("secure", false),
        in_dialog: flag("in_dialog", false),
        default_button: flag("default_button", false),
        address_bar: flag("address_bar", false),
        value: text("value"),
        forward: flag("forward", false),
    };
    let turn = Turn {
        aborted: flag("aborted", false),
        actions: n("actions"),
        idle_secs: n("idle"),
        actions_last_second: n("rate"),
        read_apps: list("read"),
        forward_apps: list("forward_allowed"),
    };
    let allowed = if flag("allowed", true) {
        vec![(app, "TEAM".to_string())]
    } else {
        vec![]
    };
    let settings = Settings {
        allowed,
        protected: list("protected"),
        caution_rule: flag("caution", true),
        ..Settings::default()
    };
    let got = classify(&action, &target, &turn, &settings);

    let same = |k: &str, v: &str| text(k).is_none_or(|want| want == v);
    let ok = match (s("expect").as_str(), &got) {
        ("allow", Decision::Allow { tier }) => {
            c.get("tier").and_then(Value::as_integer) == Some(*tier as i64)
        }
        (
            "confirm",
            Decision::Confirm {
                rule,
                sentence,
                detail,
            },
        ) => {
            text("rule").as_deref() == Some(rule.as_str())
                && same("sentence", sentence)
                && same("detail", detail.as_deref().unwrap_or(""))
        }
        ("consent", Decision::AskConsent) => true,
        ("forward", Decision::AskForward) => true,
        (want, Decision::Refuse { status, rule }) => {
            let status = match status {
                Refusal::Aborted => "aborted",
                Refusal::Limit => "limit",
                Refusal::Blocked => "blocked",
            };
            want == status && text("rule").as_deref() == Some(rule.as_str())
        }
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(format!("got {got:?}"))
    }
}

#[test]
fn every_case_in_policy_cases_toml_passes() {
    let all = cases();
    let failures: Vec<String> = all
        .iter()
        .filter_map(|c| {
            run(c)
                .err()
                .map(|e| format!("{:?}: {e}", c["name"].as_str().unwrap_or("?")))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} cases fail:\n{}",
        failures.len(),
        all.len(),
        failures.join("\n")
    );
}

#[test]
fn every_rule_in_the_policy_files_has_a_case() {
    let ids = [&*CONSEQUENTIAL, &*PROTECTED].into_iter().flat_map(|t| {
        t.values()
            .filter_map(|section| section.get("id")?.as_str())
            .collect::<Vec<_>>()
    });
    let ids: Vec<&str> = ids
        .chain(SHORTCUTS.get("id").and_then(Value::as_str))
        .collect();
    let covered: Vec<String> = cases()
        .iter()
        .filter_map(|c| Some(c.get("rule")?.as_str()?.to_string()))
        .collect();
    for id in ids {
        assert!(
            covered.iter().any(|r| r == id),
            "no case in policy/cases.toml covers {id}"
        );
    }
}

#[test]
fn the_gate_reads_clickwings_bundle_id_from_its_one_spelling() {
    assert!(SELF_BUNDLE_ID.starts_with("com.") && !SELF_BUNDLE_ID.contains(' '));
}

#[test]
fn a_chord_folds_aliases_sides_and_order() {
    assert_eq!(combo("Shift+LCmd+Enter"), combo("cmd+shift+return"));
    assert_eq!(combo("backspace").1, "delete");
    assert!(is_navigation(&combo("shift+tab")) && !is_navigation(&combo("cmd+tab")));
}

#[test]
fn keys_outside_the_allow_list_are_refused() {
    for ok in [
        "Enter",
        "cmd+s",
        "shift+tab",
        "F5",
        "cmd+shift+]",
        "a",
        "pagedown",
        "esc",
    ] {
        assert!(key_allowed(ok), "{ok}");
    }
    for bad in [
        "",
        "cmd",
        "cmd+shift",
        "a+b",
        "f21",
        "hyper+x",
        "cmd+é",
        "return; rm",
        "power",
    ] {
        assert!(!key_allowed(bad), "{bad}");
    }
}
