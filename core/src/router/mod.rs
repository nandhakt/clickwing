//! Chooses the path of a request (spec: Router and fast path): fixed rules for the few commands
//! that need no model. It reads the tree and gives refs; only the session acts, through the gate.

mod grammar;

pub use grammar::{Command, parse};
use serde_json::Value;

const SAME: f64 = 0.90;
const CLOSE: f64 = 0.75;

/// The ref of the one element with this label: exactly one is the same, and no other is close.
pub(crate) fn named(tree: &Value, label: &str) -> Option<String> {
    let want = normal(label);
    let (mut found, mut next) = (None, 0.0_f64);
    walk(tree, &mut |node| {
        let (Some(r), Some(name)) = (node["ref_id"].as_str(), node["name"].as_str()) else {
            return;
        };
        let score = similarity(&want, &normal(name));
        match &found {
            Some((best, _)) if *best >= score => next = next.max(score),
            _ => {
                if let Some((was, _)) = found.replace((score, r.to_string())) {
                    next = next.max(was);
                }
            }
        }
    });
    found
        .filter(|(best, _)| *best >= SAME && next < CLOSE)
        .map(|(_, r)| r)
}

/// The ref of the scroll area that has the focus, or else of the largest one. The driver gives
/// a scroll area a ref only if there is something to scroll.
pub(crate) fn scroll_area(tree: &Value) -> Option<String> {
    if let Some(Some(r)) = around_focus(tree, None) {
        return Some(r.into());
    }
    let mut largest: Option<(f64, String)> = None;
    walk(tree, &mut |node| {
        if let Some(r) = scrolls(node) {
            let b = &node["bounds"];
            let side = |k: &str| b[k].as_f64().unwrap_or(0.0);
            let size = side("width") * side("height");
            if largest.as_ref().is_none_or(|(s, _)| size > *s) {
                largest = Some((size, r.into()));
            }
        }
    });
    largest.map(|(_, r)| r)
}

fn scrolls(node: &Value) -> Option<&str> {
    node["ref_id"]
        .as_str()
        .filter(|_| node["role"] == "scrollarea")
}

/// Some once the focused element is found: with the innermost scroll area it is in, if any.
fn around_focus<'a>(node: &'a Value, within: Option<&'a str>) -> Option<Option<&'a str>> {
    let within = scrolls(node).or(within);
    let mut states = node["states"].as_array().into_iter().flatten();
    // The innermost focused element counts: web content says its whole page has the focus.
    let below = children(node).find_map(|c| around_focus(c, within));
    below.or_else(|| states.any(|s| s == "focused").then_some(within))
}

fn children(node: &Value) -> impl Iterator<Item = &Value> {
    node["children"].as_array().into_iter().flatten()
}

fn walk(node: &Value, see: &mut impl FnMut(&Value)) {
    see(node);
    for c in children(node) {
        walk(c, see);
    }
}

/// Lower case, with letters and digits only: "Save…" and "save" are one label.
fn normal(label: &str) -> Vec<char> {
    let lower = label.to_lowercase();
    let words = lower.split(|c: char| !c.is_alphanumeric());
    let words: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
    words.join(" ").chars().collect()
}

/// Normalised Levenshtein: 1 for the same text, 0 for nothing in common. Empty is like nothing.
fn similarity(a: &[char], b: &[char]) -> f64 {
    let longest = a.len().max(b.len());
    // A label far longer or shorter cannot be close, and some are whole paragraphs.
    if a.is_empty() || b.is_empty() || a.len().abs_diff(b.len()) * 4 > longest {
        return 0.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = change.min(corner + 1).min(row[j] + 1);
        }
    }
    1.0 - row[b.len()] as f64 / longest as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_fixed_commands_parse() {
        let click = |l: &str| Some(Command::Click(l.into()));
        let app = |l: &str| Some(Command::Activate(l.into()));
        for (text, want) in [
            ("Stop.", Some(Command::Stop)),
            ("cancel", Some(Command::Stop)),
            ("  Scroll   down. ", Some(Command::Scroll("down"))),
            ("page down", Some(Command::Scroll("down"))),
            ("Scroll up", Some(Command::Scroll("up"))),
            ("Press Escape.", Some(Command::Press("escape"))),
            ("press down arrow", Some(Command::Press("down"))),
            ("Switch to Visual Studio Code.", app("Visual Studio Code")),
            ("click Save", click("Save")),
            ("Open Downloads.", click("Downloads")),
            // Return is never a fast command, and neither is anything it only half knows.
            ("press enter", None),
            ("press return", None),
            ("press command s", None),
            ("stop the music", None),
            ("scroll down twice", None),
            ("click", None),
            ("switch to", None),
            ("please click Save", None),
            ("", None),
        ] {
            assert_eq!(parse(text), want, "{text:?}");
        }
    }

    #[test]
    fn a_label_matches_only_when_it_is_the_one() {
        let tree = |names: &[&str]| {
            let all = names.iter().enumerate();
            let all = all.map(|(i, n)| json!({ "name": n, "ref_id": format!("@s1:e{i}") }));
            json!({ "role": "window", "name": "Save", "children": all.collect::<Vec<_>>() })
        };
        let found = |names: &[&str], label: &str| named(&tree(names), label);
        let first = Some("@s1:e0".to_string());
        // The window's own name has no ref, so it is not in the way.
        assert_eq!(found(&["Save…", "Cancel"], "save"), first);
        assert_eq!(found(&["Documents", "Downloads"], "documents"), first);
        assert_eq!(found(&["Cancel", "Archive"], "Save"), None);
        assert_eq!(found(&["Save", "Save"], "Save"), None, "two of them");
        assert_eq!(found(&["Item 1", "Item 2"], "Item 1"), None, "one is close");
        assert_eq!(
            found(&["Item 2", "Item 1"], "Item 1"),
            None,
            "either way round"
        );
        assert_eq!(found(&["Same"], "Save"), None, "close is not the same");
        assert_eq!(found(&["", "…"], "…"), None, "nothing to compare");
        assert_eq!(found(&["Reply to all"], "Reply to al"), first, "0.91");
    }

    #[test]
    fn the_focused_scroll_area_or_the_largest_scrolls() {
        let area = |r: &str, w: u32, states: &[&str], inside: Value| {
            json!({ "role": "scrollarea", "ref_id": r, "bounds": { "width": w, "height": 10 },
                "children": [{ "role": "textarea", "states": states, "children": [inside] }] })
        };
        let window = |a: Value, b: Value| json!({ "role": "window", "children": [a, b] });
        let none = || json!({});
        let small = |states: &[&str]| area("@s1:e1", 10, states, none());
        let big = || area("@s1:e2", 90, &[], none());
        let of = |t: Value| scroll_area(&t);
        assert_eq!(of(window(small(&["focused"]), big())).unwrap(), "@s1:e1");
        assert_eq!(of(window(small(&[]), big())).unwrap(), "@s1:e2");
        // The focus is elsewhere: the largest.
        let field = json!({ "role": "textfield", "states": ["focused"] });
        assert_eq!(
            of(window(field, window(small(&[]), big()))).unwrap(),
            "@s1:e2"
        );
        // A page that says it has the focus, with a focused box inside: the box's.
        let nested = area("@s1:e3", 90, &["focused"], small(&["focused"]));
        assert_eq!(of(nested).unwrap(), "@s1:e1");
        // No ref: there is nothing to scroll.
        assert_eq!(of(json!({ "role": "scrollarea" })), None);
    }
}
