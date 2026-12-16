//! ClickWing's trusted core. The layout and the rules are in `AGENTS.md`; the design is in
//! `specs/ClickWing build spec.md`.

// Private: only the session reaches the driver, and only through the gate (rule 1).
mod driver;
// The fast path: fixed commands, matched without a model.
pub mod router;
// How long each stage of a turn took, for the latency log.
pub mod profile;
// The policy gate: pure, so its types are public.
pub mod policy;
// The one door to the driver: every observe and act passes the gate here.
pub mod session;
// The socket the MCP bridge relays tool calls through: token and signature checked first.
pub mod bridge_server;
// The limits on annotate: shapes per call and on screen.
pub mod annotate;
// The engines: the person's own Claude Code, boxed to the four tools.
pub mod engines;
// The four tools as the model calls them: validated against the schema, then run by the session.
pub mod tools;
// The action log and the files every log shares.
pub mod log;
// The person's settings, signed so that nothing else can change them.
pub mod settings;
// What the person does with the real keyboard and pointer while a turn runs.
pub mod hands;
// What the Mac app calls: settings, engines and one turn at a time.
pub mod app;
