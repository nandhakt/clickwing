//! How long each stage of one turn took (spec: Profiler). Timings and counts only.

use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct Timings {
    /// When the request was sent, and when it went on to an engine.
    pub sent: Instant,
    pub asked: Option<Instant>,
    infer: Option<f64>,
    pub(crate) route: f64,
    pub(crate) observe: Vec<f64>,
    pub(crate) gate: Vec<f64>,
    pub(crate) driver: Vec<f64>,
    pub(crate) feedback: Vec<f64>,
    /// Spent on the person's answers and pauses. Never part of a stage.
    pub(crate) waited: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Timings {
            sent: Instant::now(),
            asked: None,
            infer: None,
            route: 0.0,
            observe: vec![],
            gate: vec![],
            driver: vec![],
            feedback: vec![],
            waited: Duration::ZERO,
        }
    }
}

/// A moment, and what had been waited by then.
pub(crate) type Mark = (Instant, Duration);

impl Timings {
    pub(crate) fn mark(&self) -> Mark {
        (Instant::now(), self.waited)
    }

    /// Milliseconds since then, without what was spent waiting on the person.
    pub(crate) fn since(&self, (at, waited): Mark) -> f64 {
        let ms = at.elapsed().saturating_sub(self.waited - waited);
        (ms.as_secs_f64() * 10_000.0).round() / 10.0
    }

    /// The engine's first tool call has arrived.
    pub(crate) fn called(&mut self) {
        if let (None, Some(asked)) = (self.infer, self.asked) {
            self.infer = Some(self.since((asked, self.waited)));
        }
    }

    /// The turn's line in the latency log.
    pub(crate) fn line(&self, turn: u64, engine: &str, fast: bool) -> Value {
        json!({ "event": "turn", "turn": turn, "engine": engine,
            "path": if fast { "fast" } else { "engine" },
            "observe_ms": self.observe, "route_ms": self.route, "infer_ms": self.infer,
            "gate_ms": self.gate, "driver_ms": self.driver, "feedback_ms": self.feedback,
            "steps": self.driver.len(), "waited_ms": self.waited.as_millis() as u64,
            "total_ms": self.since((self.sent, Duration::ZERO)) })
    }
}
