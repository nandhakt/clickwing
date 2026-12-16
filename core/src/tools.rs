//! The four tools as the model calls them through the bridge (spec: Tool contract, Validation).
//! Every call is checked against `schema/tools.json`, the same file the bridge lists, before
//! anything runs: unknown fields, bad refs, missing per-op fields and keys outside the
//! allow-list are `invalid`, with no partial execution. Then the session runs it, through the
//! gate.

use crate::bridge_server::Tools;
use crate::policy::{Op, key_allowed};
use crate::session::{ActResult, Request, Session, Shell, Status, StepResult};
use serde_json::{Map, Value, json};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

static SCHEMAS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../schema/tools.json")).expect("schema/tools.json")
});
/// The one pattern in the schema: a full ref.
const REF_PATTERN: &str = "^@[a-z0-9]+:e[0-9]+$";
/// Labels and values reach the model cut to this many characters (spec: Reading apps as text).
const MAX_LABEL: usize = 200;

/// The bridge server's tools, run by the session it shares with the turn.
pub struct SessionTools<S: Shell>(pub Arc<Mutex<Session<S>>>);

impl<S: Shell + Send + 'static> Tools for SessionTools<S> {
    /// Waits for a running call, so the clock stands still while the person is being asked.
    fn turn_left(&mut self) -> Result<Duration, String> {
        let s = self.0.lock().unwrap_or_else(|p| p.into_inner());
        s.turn_left()
    }

    fn call(&mut self, name: &str, args: &Value) -> Value {
        if let Err(why) = validate(name, args) {
            return json!({ "status": "invalid", "error": why });
        }
        // ponytail: the lock is held for a whole call; M15's abort flag must not wait on it.
        let mut s = self.0.lock().unwrap_or_else(|p| p.into_inner());
        s.times.called();
        match name {
            "observe" => observe(&mut s, args),
            "act" => act(&mut s, args),
            "annotate" => match s.annotate(args) {
                Ok(()) => json!({ "status": "executed" }),
                Err(why) => json!({ "status": "invalid", "error": why }),
            },
            _ => {
                let choices: Vec<String> = strings(&args["choices"]);
                match s.ask(args["question"].as_str().unwrap_or(""), &choices) {
                    Some(answer) => json!({ "answer": answer }),
                    None => json!({ "status": "dismissed" }),
                }
            }
        }
    }
}

fn observe<S: Shell>(s: &mut Session<S>, args: &Value) -> Value {
    if args["view"] == "image" {
        // ponytail: window images arrive with M19.
        return json!({ "status": "invalid", "error": "view image is not available yet" });
    }
    let app = match args["app"].as_str() {
        Some(a) => a.to_string(),
        None => match s.frontmost_app() {
            Some(a) => a,
            None => return json!({ "status": "invalid", "error": "no frontmost app" }),
        },
    };
    match s.observe(&app, args["root"].as_str()) {
        Ok(snap) => json!({ "status": "executed", "untrusted_ui_content": {
            "app": snap.app, "snapshot_id": snap.id, "complete": snap.complete,
            "tree": cleaned(&snap.tree).to_string() } }),
        Err(r) => step_json("observe", &r),
    }
}

fn act<S: Shell>(s: &mut Session<S>, args: &Value) -> Value {
    let steps = args["steps"].as_array().cloned().unwrap_or_default();
    let field = |x: &Value, k: &str| x[k].as_str().map(str::to_string);
    let requests: Vec<Request> = steps
        .iter()
        .map(|x| Request {
            op: x["op"].as_str().and_then(Op::parse),
            target: field(x, "ref"),
            app: field(x, "app"),
            text: field(x, "text"),
            key: field(x, "key"),
            direction: field(x, "direction"),
            reason: field(x, "reason"),
        })
        .collect();
    act_json(&steps, &s.act(&requests))
}

/// The spec's `act` result: one entry per step that ran or was refused, where the batch
/// stopped if it stopped early, and the fresh tree as untrusted content.
fn act_json(steps: &[Value], r: &ActResult) -> Value {
    let results: Vec<Value> = r
        .results
        .iter()
        .zip(steps)
        .map(|(x, step)| step_json(step["op"].as_str().unwrap_or(""), x))
        .collect();
    let mut out = Map::new();
    let last = r.results.len().saturating_sub(1);
    let stopped = r.results.len() < steps.len()
        || r.results
            .last()
            .is_some_and(|x| x.status != Status::Executed);
    out.insert("results".into(), results.into());
    if stopped {
        out.insert("stopped_at".into(), last.into());
    }
    if let Some(t) = &r.tree {
        out.insert(
            "untrusted_ui_content".into(),
            json!({ "app": t.app, "snapshot_id": t.id, "tree": cleaned(&t.tree).to_string() }),
        );
    }
    out.into()
}

fn step_json(op: &str, r: &StepResult) -> Value {
    let mut v = json!({ "op": op, "status": r.status.as_str(), "tier": r.tier });
    if r.confirmed {
        v["confirmed"] = true.into();
    }
    v
}

/// Labels and values cut to 200 characters and stripped of control characters.
fn cleaned(node: &Value) -> Value {
    match node {
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, v)| match (k.as_str(), v) {
                    ("name" | "value" | "description", Value::String(t)) => {
                        let t: String = t
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(MAX_LABEL)
                            .collect();
                        (k.clone(), t.into())
                    }
                    _ => (k.clone(), cleaned(v)),
                })
                .collect(),
        ),
        Value::Array(a) => a.iter().map(cleaned).collect(),
        v => v.clone(),
    }
}

/// The schema, then what the schema cannot say: each op's own fields and the key allow-list.
/// The error goes back to the model as it is, so it names the place and what belongs there.
pub fn validate(name: &str, args: &Value) -> Result<(), String> {
    let tools = SCHEMAS.as_array().expect("a list of tools");
    let tool = tools.iter().find(|t| t["name"] == name).ok_or_else(|| {
        let all: Vec<_> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        format!("no tool {}; the tools are {}", quoted(name), all.join(", "))
    })?;
    check(&tool["inputSchema"], args, name)?;
    for (i, step) in args["steps"].as_array().into_iter().flatten().enumerate() {
        let op = step["op"].as_str().unwrap_or("");
        let needs: &[&str] = match op {
            "type" | "set_value" | "select" => &["ref", "text"],
            "scroll" => &["ref", "direction"],
            "press" => &["app", "key"],
            "launch" => &["app"],
            "wait" => &["app", "text"],
            _ => &["ref"],
        };
        if let Some(k) = needs.iter().find(|k| step.get(**k).is_none()) {
            return Err(format!("act.steps[{i}]: {op} needs {k}"));
        }
        if step["key"].as_str().is_some_and(|k| !key_allowed(k)) {
            return Err(format!(
                "act.steps[{i}].key: not an allowed key; use one key or chord, for example \
                 Enter or cmd+s"
            ));
        }
    }
    for (i, shape) in args["shapes"].as_array().into_iter().flatten().enumerate() {
        let kind = shape["shape"].as_str().unwrap_or("");
        let mut needs: Vec<&str> = match kind {
            "label" => vec!["text"],
            "checklist" => vec!["items"],
            _ => vec![],
        };
        if shape.get("ref").is_none() {
            match kind {
                "clear" => {}
                "outline" => needs.extend(["x", "y", "width", "height"]),
                _ => needs.extend(["x", "y"]),
            }
        }
        if let Some(k) = needs.iter().find(|k| shape.get(**k).is_none()) {
            let place = ["x", "y", "width", "height"].contains(k);
            let or = if place { ", or a ref" } else { "" };
            return Err(format!("annotate.shapes[{i}]: {kind} needs {k}{or}"));
        }
    }
    Ok(())
}

/// The subset of JSON Schema that `schema/tools.json` uses.
fn check(schema: &Value, v: &Value, at: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("{at}: {why}"));
    if let Some(allowed) = schema["enum"].as_array()
        && !allowed.contains(v)
    {
        return bad(&format!("must be one of {}", list(allowed)));
    }
    match schema["type"].as_str() {
        Some("object") => {
            let Some(m) = v.as_object() else {
                return bad("must be an object");
            };
            let props = schema["properties"].as_object().expect("properties");
            if schema["additionalProperties"] == false {
                let unknown: Vec<&String> = m.keys().filter(|k| !props.contains_key(*k)).collect();
                if !unknown.is_empty() {
                    return bad(&misplaced(props, &unknown));
                }
            }
            for (k, x) in m {
                if let Some(p) = props.get(k) {
                    check(p, x, &format!("{at}.{k}"))?;
                }
            }
            for k in schema["required"].as_array().into_iter().flatten() {
                if !m.contains_key(k.as_str().unwrap_or("")) {
                    return bad(&format!("missing {k}"));
                }
            }
        }
        Some("array") => {
            let Some(a) = v.as_array() else {
                return bad("must be a list");
            };
            let (n, min) = (a.len() as u64, schema["minItems"].as_u64().unwrap_or(0));
            let max = schema["maxItems"].as_u64().unwrap_or(u64::MAX);
            if n < min || n > max {
                return bad(&format!("has {n} items; it must have {min} to {max}"));
            }
            for (i, x) in a.iter().enumerate() {
                check(&schema["items"], x, &format!("{at}[{i}]"))?;
            }
        }
        Some("string") => {
            let Some(t) = v.as_str() else {
                return bad("must be text");
            };
            if let Some(max) = schema["maxLength"].as_u64()
                && t.chars().count() as u64 > max
            {
                return bad(&format!("is too long; at most {max} characters"));
            }
            match schema["pattern"].as_str() {
                None => {}
                Some(REF_PATTERN) if is_ref(t) => {}
                Some(REF_PATTERN) => {
                    return bad("must be a ref from the newest tree, such as @s1:e4");
                }
                Some(_) => return bad("a pattern the core cannot check"),
            }
        }
        Some("integer") => {
            let Some(n) = v.as_i64() else {
                return bad("must be a whole number");
            };
            if schema["minimum"].as_i64().is_some_and(|m| n < m)
                || schema["maximum"].as_i64().is_some_and(|m| n > m)
            {
                return bad(&format!(
                    "must be from {} to {}",
                    schema["minimum"], schema["maximum"]
                ));
            }
        }
        _ => return bad("a type the core cannot check"),
    }
    Ok(())
}

/// Why these fields are wrong here: they belong one level down, inside each item of a list, or
/// they are in no field list at all.
fn misplaced(props: &Map<String, Value>, unknown: &[&String]) -> String {
    let names = |ks: &[&String]| ks.iter().map(|k| quoted(k)).collect::<Vec<_>>().join(", ");
    for (name, p) in props {
        let Some(inner) = p["items"]["properties"].as_object() else {
            continue;
        };
        let (inside, _): (Vec<&String>, Vec<_>) =
            unknown.iter().partition(|k| inner.contains_key(**k));
        if !inside.is_empty() {
            return format!(
                "{} must be inside each {}, as in {{\"{name}\": [{{\"{}\": ...}}]}}",
                names(&inside),
                name.trim_end_matches('s'),
                inside[0]
            );
        }
    }
    let known: Vec<&String> = props.keys().collect();
    format!(
        "no field {}; the fields are {}",
        names(unknown),
        names(&known)
    )
}

/// A name the model sent, cut short: it goes back in an error.
fn quoted(name: &str) -> String {
    format!("{:?}", name.chars().take(40).collect::<String>())
}

fn list(values: &[Value]) -> String {
    strings(&Value::from(values)).join(", ")
}

fn is_ref(s: &str) -> bool {
    let Some((id, n)) = s.strip_prefix('@').and_then(|r| r.split_once(":e")) else {
        return false;
    };
    let lower = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    !id.is_empty()
        && id.bytes().all(lower)
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
}

fn strings(v: &Value) -> Vec<String> {
    let all = v.as_array().into_iter().flatten();
    all.filter_map(|x| x.as_str().map(str::to_string)).collect()
}

#[cfg(test)]
mod tests;
