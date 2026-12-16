//! The engines (spec: Engines). Each sees the same four tools and the same system prompt, and
//! each is untrusted: its tool calls reach the desktop only through the session's gate.

use std::time::Duration;

pub mod api;
pub mod claude_code;
pub mod keys;

/// The one system prompt, `prompts/planner.md`.
pub(crate) const PROMPT: &str = include_str!("../../../prompts/planner.md");

/// The session's `turn_left`, for an engine whose tool calls arrive by another way.
pub type TurnLeft = Box<dyn FnMut() -> Result<Duration, String> + Send>;

/// A blocking engine: the spec's trait, without async (DECISIONS.md, D19 and D21).
pub trait Engine {
    /// Sends the person's request and returns when the turn ends.
    fn send_turn(&mut self, text: &str) -> Result<TurnEnd, EngineError>;
    /// Ends any running harness; the next turn starts it again.
    fn stop(&mut self);
}

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    NotInstalled,
    NotSignedIn,
    Ready,
    Failed(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum EngineError {
    /// The conformance check failed: the engine is now off.
    Conformance(String),
    Failed(String),
}

/// How a turn ended.
#[derive(Debug, Default)]
pub struct TurnEnd {
    /// The model's final answer, for the person.
    pub answer: String,
    pub is_error: bool,
    /// The tools it called, in order.
    pub tools_used: Vec<String>,
    /// ClickWing did it by its own fixed rules, and no engine was asked.
    pub fast: bool,
    /// The model that gave the answer, as its reply names it. The panel shows this one, not
    /// the one asked for.
    pub model: String,
}
