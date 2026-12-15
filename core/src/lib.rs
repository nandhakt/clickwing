//! ClickWing's trusted core. The layout and the rules are in `AGENTS.md`; the design is in
//! `specs/ClickWing build spec.md`.

// Private: nothing outside the core reaches the driver (rule 1).
#[allow(
    dead_code,
    reason = "the policy gate (M5) is its only caller; remove this then"
)]
mod driver;

// The policy gate. Private until the session layer calls it (rule 1).
#[allow(
    dead_code,
    reason = "the session layer is its caller; remove this then"
)]
mod policy;
