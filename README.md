<picture>
  <source media="(prefers-color-scheme: dark)" srcset="design/replacekit/logos/clickwing-lockup-dark.svg">
  <img src="design/replacekit/logos/clickwing-lockup.svg" alt="ClickWing" height="48">
</picture>

# ClickWing

ClickWing is a free, open-source macOS menu bar app that operates your desktop apps when you ask it to, by voice or by typing, using the model you choose. It works through the accessibility tree without moving your pointer or taking over your screen, asks before anything consequential, and never gives the model a shell, a file tool or a browser of its own.

**Status: not released.** There is nothing to install yet. The design is complete and the first milestones are being built.

## Requirements

- macOS 26 or later.
- **Apple silicon only.** ClickWing 1.0 does not support Intel Macs.

## How it is built

- A Swift shell (menu bar, panels, overlay) and a Rust core, in one signed app.
- One policy gate in the core decides every action from the real target on screen. Sending, deleting, paying and similar actions need your confirmation every time.
- The list of consequential words (Send, Delete, Pay and so on) covers English first; other languages follow. The default button of any dialog, and the rule that asks before acting in another app after reading a web page, mail or messages, apply in every language.
- In Background mode, the default, the model never moves focus. In a web field ClickWing sets the text and reads it back. Text areas and rich text editors cannot be typed into that way, nor can a field where the set text does not stick: ClickWing then asks whether it may bring the app to the front for that turn, types, and gives the front back. A key press or pointer movement from you stops it. A page that reacts only to key presses, as some search boxes do, may keep the text yet not react to it, and ClickWing cannot always tell.
- The model sees four tools: `observe`, `act`, `annotate` and `ask_user`.
- Engines planned for 1.0: Claude Code on your own Claude plan, API keys (Anthropic, any OpenAI-compatible endpoint, OpenRouter) and, as an experiment that is off by default, local models through Ollama or LM Studio. Results with a local model depend on the model and on your Mac: a 9B model with the context ClickWing uses (32,768 tokens) needs more than 16 GB of memory. ClickWing sets Ollama's context length itself, so there is nothing to configure.
- No telemetry.

The full design is in [the build spec](specs/ClickWing%20build%20spec.md). What the first tests found is in [docs/PHASE0.md](docs/PHASE0.md).

## Working on it

```bash
make test
```

This runs the secret scan, formatting, lints, unit tests and dependency checks, the same as CI. It needs the Rust toolchain named in `rust-toolchain.toml`, `gitleaks` and `cargo-deny`.

Contributors and coding agents: read [AGENTS.md](AGENTS.md) first. It holds six rules that are never traded away. One of them is about the interface: UI follows [design/replacekit/DESIGN.md](design/replacekit/DESIGN.md), with no raw colours or sizes in views.

## Security

See [SECURITY.md](SECURITY.md) for how to report a vulnerability.

## Licence

ClickWing is [MIT licensed](LICENSE), copyright 2026 Nandha Kumaran KT. The logos and the ClickWing name are not MIT: see [design/replacekit/LICENSE.md](design/replacekit/LICENSE.md). It bundles [agent-desktop](https://github.com/vercel-labs/agent-desktop), which is Apache-2.0; see [third_party/NOTICE](third_party/NOTICE).
