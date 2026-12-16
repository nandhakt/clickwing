//! CLICKWING_TEST_ONLY. `make bench` (AT-25): how long each stage takes, from the latency log
//! that every turn writes. The stages and their targets are the spec's.

use super::{APP, Table, Value, env, fs, open_session, wait_for, with_apps};
use std::path::Path;
use std::process::Command;

const ROUNDS: usize = 5;
/// Ten commands that leave the fixtures as they were, so that every round is the same.
const COMMANDS: [&str; 10] = [
    "click Save",
    "click Archive",
    "click Next item",
    "scroll down",
    "scroll up",
    "press escape",
    "press left",
    "press right",
    "switch to FixtureNotes",
    "switch to FixtureApp",
];

/// False if AT-25 fails or a command did not run.
pub fn run(driver: &Path, bridge: Option<&Path>, tasks: &[String]) -> bool {
    let log = env::temp_dir().join(format!("clickwing-bench-{}", std::process::id()));
    let _ = fs::remove_file(&log);
    println!(
        "{}, macOS {}",
        says("sysctl", "-n hw.model"),
        says("sw_vers", "-productVersion")
    );
    let ok = fast(driver, &log) && {
        // Only when asked for: it uses the person's plan, or their key.
        env::var("CLICKWING_ENGINE").is_err() || engine(driver, bridge, tasks, &log)
    };
    let _ = fs::remove_file(&log);
    ok
}

fn fast(driver: &Path, log: &Path) -> bool {
    let apps = [APP.to_string(), "FixtureNotes".into()];
    let mut turns = vec![];
    let done = with_apps(&apps, "long", |tmp| {
        let mut s = open_session(driver, tmp, log, &apps, &Table::new())?;
        for app in &apps {
            wait_for(&mut s, app, "Page at the top")?;
        }
        s.begin_turn();
        for command in std::iter::once(COMMANDS[9]).chain([COMMANDS; ROUNDS].into_iter().flatten())
        {
            s.read_ahead();
            s.begin_turn();
            let status = s.fast(command).map_or("engine", |r| r.status.as_str());
            s.log_times("fast", true);
            s.end_turn();
            if status != "executed" {
                return Err(format!("{command:?}: {status}"));
            }
        }
        turns = lines(log);
        turns.remove(0); // it only brought FixtureApp to the front
        Ok(())
    });
    if let Err(e) = done {
        println!("FAIL bench: {e}");
        return false;
    }
    println!(
        "\nFast path: {} commands, {ROUNDS} times each, the window read ahead\n",
        COMMANDS.len()
    );
    let of = |click: bool| -> Vec<Value> {
        let all = turns.iter().zip(COMMANDS.iter().cycle());
        all.filter(|(_, c)| c.starts_with("click") == click)
            .map(|(t, _)| t.clone())
            .collect()
    };
    let (click, other) = (of(true), of(false));
    header();
    row("Observe", &all(&turns, "observe_ms"), 50.0, 400.0);
    row("Route", &all(&turns, "route_ms"), 10.0, 30.0);
    let gate = row("Gate", &all(&turns, "gate_ms"), 15.0, 50.0);
    row("Driver, click", &all(&click, "driver_ms"), 610.0, 680.0);
    row("Driver, other", &all(&other, "driver_ms"), 180.0, 250.0);
    row("Feedback", &all(&turns, "feedback_ms"), 16.0, 50.0);
    let whole = row("Whole click", &all(&click, "total_ms"), 700.0, f64::NAN);
    let rest = row("Whole other", &all(&other, "total_ms"), 270.0, f64::NAN);
    let ok = whole.0 <= 700.0 && rest.0 <= 270.0 && gate.1 <= 50.0;
    println!(
        "\n{} AT-25: click and other medians, gate 95th percentile",
        if ok { "ok  " } else { "FAIL" }
    );
    ok
}

fn engine(driver: &Path, bridge: Option<&Path>, tasks: &[String], log: &Path) -> bool {
    let _ = fs::remove_file(log);
    let mut failed = 0;
    for task in tasks.iter().flat_map(|t| [t; ROUNDS]) {
        if let Err(e) = super::run(driver, bridge, Path::new(task), Some(log)) {
            failed += 1;
            println!("FAIL {task}: {e}");
        }
    }
    let turns = lines(log);
    let name = env::var("CLICKWING_ENGINE").unwrap_or_default();
    let model = env::var("CLICKWING_MODEL").unwrap_or("its default model".into());
    println!(
        "\n{name}, {model}: {} turns, {failed} not completed\n",
        turns.len()
    );
    let infer = if name == "claude" {
        (1500.0, 4000.0)
    } else {
        (800.0, 2500.0)
    };
    header();
    row("Observe", &all(&turns, "observe_ms"), 230.0, 400.0);
    row("Infer", &all(&turns, "infer_ms"), infer.0, infer.1);
    row("Gate", &all(&turns, "gate_ms"), 15.0, 50.0);
    row("Driver", &all(&turns, "driver_ms"), 610.0, 680.0);
    row("Feedback", &all(&turns, "feedback_ms"), 16.0, 50.0);
    row("Whole turn", &all(&turns, "total_ms"), f64::NAN, f64::NAN);
    failed == 0
}

/// The turns in the log, in order.
fn lines(log: &Path) -> Vec<Value> {
    let text = fs::read_to_string(log).unwrap_or_default();
    let all = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok());
    all.filter(|l| l["event"] == "turn").collect()
}

/// One stage's times over these turns: a number each, or a list.
fn all(turns: &[Value], stage: &str) -> Vec<f64> {
    let each = turns.iter().flat_map(|t| match &t[stage] {
        Value::Array(a) => a.clone(),
        one => vec![one.clone()],
    });
    each.filter_map(|v| v.as_f64()).collect()
}

fn header() {
    println!("| Stage | Count | Median (ms) | Target | 95th percentile (ms) | Limit |");
    println!("| --- | --- | --- | --- | --- | --- |");
}

/// Prints one stage, and gives its median and 95th percentile.
fn row(stage: &str, ms: &[f64], target: f64, limit: f64) -> (f64, f64) {
    let mut ms = ms.to_vec();
    ms.sort_by(f64::total_cmp);
    let at = |part: f64| {
        let rank = (ms.len() as f64 * part).ceil() as usize;
        ms.get(rank.max(1) - 1).copied().unwrap_or(f64::NAN)
    };
    let (median, high) = (at(0.5), at(0.95));
    let want = |x: f64| {
        if x.is_nan() {
            "none".into()
        } else {
            format!("{x:.0}")
        }
    };
    println!(
        "| {stage} | {} | {median:.1} | {} | {high:.1} | {} |",
        ms.len(),
        want(target),
        want(limit)
    );
    (median, high)
}

fn says(program: &str, args: &str) -> String {
    let out = Command::new(program).args(args.split(' ')).output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_median_and_the_95th_percentile_are_the_nearest_ranks() {
        let ms: Vec<f64> = (1..=20).rev().map(f64::from).collect();
        assert_eq!(super::row("test", &ms, 1.0, 1.0), (10.0, 19.0));
        assert_eq!(super::row("test", &[7.0], 1.0, 1.0), (7.0, 7.0));
        assert!(super::row("test", &[], 1.0, 1.0).0.is_nan());
    }
}
