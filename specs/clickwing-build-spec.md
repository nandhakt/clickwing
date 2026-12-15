# ClickWing: build spec (summary)

Full spec: `specs/ClickWing build spec.md` in this repository.

Written 2026-12-15. Phase 0 (the spike) is done, including its two manual checks; see `docs/PHASE0.md`.

## What it is
A free, MIT-licensed macOS menu bar app that operates desktop apps by voice or typed request, using the model the person chooses. It is a separate open-source project, not part of the paid ReplaceKit bundle. Mac first; Windows and Linux later.

## Decided on 2026-12-15
- Free and open source under MIT.
- macOS first, then Windows and Linux.
- People can use their Claude plan (through their own installed Claude Code) and their ChatGPT plan (through Codex).

## Decided later on 2026-12-15, after phase 0
- Codex on a ChatGPT plan is out of 1.0 and moved to Later: it could not be limited to ClickWing's four tools. 1.0 engines are Claude Code, API keys (Anthropic, OpenAI-compatible, OpenRouter) and Ollama.
- 1.0 supports Apple silicon only.
- No code is copied from other projects; everything is written fresh under MIT.
- Every screen uses the ReplaceKit App Design System (`design/replacekit/DESIGN.md`).
- The driver stays a CLI in 1.0, with its state in a private folder wiped after every turn.
- One Accessibility grant to the app is enough, and ClickWing does not ask for Input Monitoring: both shown by the manual checks.

## Main design choices in the spec
- Stack: SwiftUI/AppKit shell, Rust core linked through UniFFI, a small Rust MCP bridge binary.
- Desktop control through one pinned `vercel-labs/agent-desktop` release bundled in the app.
- One policy gate in the core decides every action from the real on-screen target. Five tiers: observe, navigate, edit, consequential (confirmation every time, cancelled after 30 seconds), blocked.
- The model gets four tools only (`observe`, `act`, `annotate`, `ask_user`). Harness shell, file and web tools are switched off. The model cannot set the mode or trigger or skip confirmation.
- Per-app consent; protected apps (password managers and similar) are never read or acted on.
- Push-to-talk with on-device speech. No telemetry. No screen content, audio or transcripts stored.
- 1.0: Background and Dry-run modes. 1.1: Drive mode. 1.2: live mode with API keys. Later: Windows and Linux.
- Cut from 1.0: webcam mode, Google subscription login (not permitted by Google), local small-model router.

## Plan
- Six phases, 22 milestones, about 32 working days to 1.0 (an estimate, not redone since Codex was removed).
- Phase 0 is a 3-day spike that must confirm the risky assumptions before building.
- 28 acceptance tests, 14 of them security tests.

## Still open
- Trademark and domain check for "ClickWing", and the bundle ID.
- Default shortcuts.
- Whether to ask Anthropic to confirm desktop control through Claude Code is acceptable use on a plan.
- Which Apple Developer account signs releases.
- Whether the action log stores control labels by default.

## Earlier review (same day)
The first draft's subscription pitch was checked against vendor rules: Claude and ChatGPT plans are usable in the way described above; Google plans are not. Freefall (MIT, released the same week) overlaps on background mode, confirmation countdown and the latency profiler.
