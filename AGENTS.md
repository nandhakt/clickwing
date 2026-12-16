# ClickWing: rules for coding agents

ClickWing is a free, MIT-licensed macOS menu bar app that operates desktop apps by voice or typed request. Every action passes one policy gate.

`CLAUDE.md` is a link to this file.

## Read first

- **The spec is the source of truth:** `specs/ClickWing build spec.md`. It has the architecture, the 22 milestones and the 29 acceptance tests. Do not restate it here; change it there.
- **What phase 0 found:** `docs/PHASE0.md`. Real flags, message shapes, timings and the reasons behind several spec rules.
- **Where the code departs from the spec:** `DECISIONS.md`.
- **The UI rules:** `design/replacekit/DESIGN.md`. The values are in `tokens.json` beside it.

## Six rules that are never traded away

1. No code path reaches the driver without passing the gate.
2. No tool is added to, or field added to, the model contract without a change to this spec.
3. No screen content stays on disk after a turn ends, and none goes in logs. Typed text and audio are never written to disk or logs.
4. No vendor credential file is read; no vendor API is called with a plan login.
5. No new network endpoint.
6. UI follows design/replacekit/DESIGN.md; no raw colours or sizes in views.

If a task seems to need one of these broken, stop and ask.

## Platform

ClickWing 1.0 runs on macOS 26 or later, on Apple silicon only. Intel Macs are not supported: nothing was tested on one. Builds are arm64.

## Standing rules

- **No code is copied from other projects.** Everything here is written fresh under MIT. A dependency is added as a dependency, with its licence, never pasted in.
- **Never touch the person's vendor logins.** Do not read, copy or store Claude Code credentials, and do not open Claude Code's configuration folder. ClickWing runs the person's own unmodified `claude`.
- **Test-only parts never ship.** The scripted shell and the test-only policy overlay live in `cli/` and `fixture/`, carry the marker `CLICKWING_TEST_ONLY`, and must make the release build fail if they reach the app bundle.
- **The driver is never run without `AGENT_DESKTOP_HOME`** set to ClickWing's private folder. Otherwise it writes ref maps into `~/.agent-desktop`.
- **Dependencies wait 7 days.** `.cargo/config.toml` makes Cargo ignore a crate version published in the last 7 days. Do not lower it or work round it to get a new release. An unused dependency fails `make test`.
- **The bundle ID is spelled in one place:** `BUNDLE_ID` in `App.xcconfig`.
- **One milestone at a time, in spec order.** Build it, run its check, commit as `M<n>: <what>`, update the status table below.
- **A departure from the spec gets a `DECISIONS.md` entry in the same commit.** A change to the tool contract, the gate or the prompt changes the spec first.
- **Ask the maintainer before** anything that spends money, creates an account or publishes, and for steps that need hands on a Mac (granting a permission, pressing real keys, the clean-Mac runs).
- **Commit under the maintainer's GitHub noreply address.** Run `git config user.email` before every commit; it must be the maintainer's `@users.noreply.github.com` address, the one on every commit in `git log`. GitHub refuses a push that exposes a private address. Do not rewrite history.
- **How a commit reaches `main`.** `main` is protected by a ruleset (`DECISIONS.md`, D10):
  1. Commit on a short-lived branch and push the branch.
  2. Wait for the `test` check to pass on it.
  3. Push the same commit to `main` as a fast-forward: `git push origin <branch>:main`.
  4. Delete the branch, locally and on GitHub.

  Never force-push and never try to get round the ruleset. When a Dependabot security pull request opens, tell the maintainer; do not merge it.
- **This tree is written to be public.** No home-folder paths, account names, hostnames, email addresses, private links, names of the maintainer's other apps, or details of the maintainer's accounts and plans in any file or commit message. Write "the maintainer"; the name appears only in `LICENSE`, `design/replacekit/LICENSE.md`, `CODEOWNERS`, `README.md` and the spec byline.
- **The logos and the ClickWing name are not MIT.** `design/replacekit/LICENSE.md` says how they may be used. `design/replacekit/` holds only `DESIGN.md`, `tokens.json`, `LICENSE.md` and `logos/`; it is the maintainer's kit, so report a problem in it and do not edit it without their approval.
- **Nothing public is built** until the maintainer confirms the bundle ID's domain, before M22. The repository itself is public; its GitHub settings are in `DECISIONS.md`, D10. Do not change them.
- **Report what ran.** Paste the result of `make test`; say which checks could not run.

## Layout

What exists today. The full planned layout is in the spec, under "Repository, build and release".

```text
App.xcconfig            BUNDLE_ID, the one place the bundle ID is set
Cargo.toml              the workspace; rust-toolchain.toml pins Rust; deny.toml sets the dependency rules
core/                   Rust crate clickwing-core: src/app.rs is what the Mac app talks to; src/settings.rs signs and checks the
                        settings; src/log.rs is the action log (M12);
                        src/driver/ wraps agent-desktop (M4); src/policy/ is the gate (M5);
                        src/hands.rs is what the person's own keys and pointer did during a turn (M15);
                        src/session.rs is the one door from a request through the gate to the driver (M6)
                        src/bridge_server/ is the socket the MCP bridge connects to (M7)
                        src/engines/claude_code/ runs the person's claude, boxed to four tools (M9);
                        src/engines/api.rs is the API-key and Ollama engines, src/engines/keys.rs the Keychain (M10);
                        src/router/ is the fast path: the grammar and label matching; src/profile.rs times each stage of a turn (M18)
                        src/tools.rs validates each tool call and hands it to the session (M9)
bridge/                 Rust binary clickwing-mcp: relays Claude Code's MCP messages to the socket, no logic (M7)
ffi/                    Rust crate clickwing-ffi: the UniFFI layer between core/ and mac/, no logic (M12)
mac/                    the Xcode project, ClickWing.app (M12): App/ (menu bar, the shell the core calls, KillSwitch.swift: Escape twice and the watchdog, M15; Access.swift: the two permissions and the speech model, M16; PushToTalk.swift and Dictation.swift: speaking a request, M17; HeldKey.swift: right Option held alone; SystemShortcuts.swift: clashes with macOS's shortcuts), Panels/ (TrustedPanel.swift asks for consent and confirmation, M14; SetupWindow.swift is onboarding, M16), Overlay/ (M13; FloatingLogo.swift is all that shows while it listens or works, D32), Design/
                        (Tokens.swift is generated; Metrics.swift holds ClickWing's own layout), ClickWingTests/
cli/                    test only: clickwing-cli, the scripted shell that runs fixture/scenarios/ (M6) and fixture/tasks/ (M9); src/bench.rs is make bench (M18)
scripts/                check-driver-door.sh: rule 1; check-design.sh: rule 6, with check-contrast; gen-tokens writes Tokens.swift and the colours
                        from tokens.json; build-core.sh and embed-helpers.sh are run by Xcode
design/replacekit/      DESIGN.md (binding), tokens.json, LICENSE.md, logos/
docs/                   PHASE0.md: what phase 0 found, the two manual checks included
schema/                 tools.json: the four tools, copied from the spec's Tool contract (a test keeps them equal)
prompts/                planner.md, the one system prompt (M9)
policy/                 the gate's rules (consequential, shortcuts, protected) and cases.toml, its table of cases
fixture/                FixtureApp/ (the test window, built as FixtureApp and FixtureNotes), TargetProbe/ (the app's
                        probe as a program), PostInput/ (AT-08's other program), panel-check.py (the checks that need a person's clicks and keys), pages/ (hostile web pages),
                        scenarios/ (one TOML file per check), tasks/ (requests for a real engine: AT-03, AT-13),
                        policy-overlay.toml (the test policy), ollama-recorder.py (measures a local model's run)
specs/                  the build spec and its one-page summary
third_party/            agent-desktop.lock (the pinned driver), its usage guide, NOTICE, licences/
.github/                workflows/ci.yml, CODEOWNERS
```

## Commands

| Command | Does |
| --- | --- |
| `make test` | Everything CI runs: secret scan, the driver-door and design checks, `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `cargo deny check`, then builds the Mac app and runs its tests. Needs the Xcode version in `.github/workflows/ci.yml` |
| `make dev` | Builds the app (Debug) and opens it. To keep the Accessibility grant from build to build, name a signing identity in `mac/Local.xcconfig`, which git ignores (see `mac/ClickWing.xcconfig`). The app can act only if the pinned driver is unpacked, as for `make test-integration` |
| `make screenshots` | Every panel and Settings section, light and dark, in `build/screenshots/`. Switches look grey there: macOS draws them so in a window that is not in front |
| `make test-integration` | Builds FixtureApp, runs every ignored test (the ones that need Accessibility, AT-06 among them), then every scenario in `fixture/scenarios/`. Sends real key events (AT-29), so nobody may use the Mac while it runs. Needs Accessibility for the app running it, `SIGN_ID` set to the hash of a codesigning identity with a team (for AT-14), no FixtureApp already open, and the pinned driver unpacked in `build/agent-desktop/<version>/aarch64/` (archive name and hashes in `third_party/agent-desktop.lock`). Must pass on the dedicated Mac before a release and whenever the pin changes |
| `make panel-check` | AT-05, AT-07, AT-08, AT-15, AT-19, AT-29 and Safari through the app's real panels, which only a person's own clicks and keys can answer. Builds and opens the app and the fixture apps, runs a stand-in model on loopback, and says what to do and what passed. No plan or key is used. It posts made-up clicks and keys at the panel (AT-08), with FixtureNotes in front. Needs Accessibility for the terminal running it and for ClickWing, the pinned driver, and a signing identity with a team in `mac/Local.xcconfig`: ClickWing uses no app that names no team, so the fixture apps are signed too. Five of its words are for M15: the stops (AT-15: `escape`, `hotkey`, `menu`), the person's input while ClickWing types (`touch`) and their switch of app (`switch`). Two are for M17: a spoken request and one discarded with Escape (AT-05: `speak`), and the spoken stop (`voice`). Quit ClickWing before starting it; quitting ClickWing later does not stop it, Control + C does. The answers are the maintainer's; an agent can only check that each word gets as far as its panel |
| `make test-engine` | AT-03, AT-13 and AT-16 on a real engine: has it carry out each request in `fixture/tasks/`. By default the person's own Claude Code (needs a signed-in `claude` on `PATH`); `CLICKWING_ENGINE=anthropic`, `openai` or `openrouter` uses the key saved for that engine (below) and prints the tokens each task used, and `ollama` a local Ollama (ClickWing sets the context length itself; do not set `OLLAMA_CONTEXT_LENGTH`); `CLICKWING_MODEL` names the model. Uses the maintainer's plan or a billed key, so CI and `make test-integration` never run it; ask before running it. Needs what `make test-integration` needs except `SIGN_ID` |
| `make bench` | AT-25: ten commands that need no model, five times each, and a table of how long each stage took. With `CLICKWING_ENGINE` set it also runs the ten AT-03 tasks five times each on that engine, which uses the maintainer's plan or a billed key: ask first. Brings the fixture apps to the front and presses keys in them, so nobody may use the Mac meanwhile. Needs what `make test-engine` needs; `claude` only if it is the engine |
| `fixture/FixtureApp/build.sh` | Builds `build/FixtureApp.app`, `build/FixtureNotes.app` and `build/TargetProbe` |

To save a key in the Keychain for an engine (here `anthropic`). Never suggest `echo` with a key, or a key anywhere in a command: it lands in the shell's history. With no pipe, `--store-key` asks for the key without showing it.

```bash
read -rs KEY && printf %s "$KEY" | cargo run -q -p clickwing-cli -- --store-key anthropic; unset KEY
```

A test that needs Accessibility is marked `#[ignore]` with its reason, so `make test` and CI skip it and `make test-integration` runs it.

## Status

| Milestone | State |
| --- | --- |
| M1, M2 (phase 0) | Done, with both manual checks: see `docs/PHASE0.md`, Manual checks |
| M3 Repository skeleton, CI, rule files | Done |
| M4 Driver wrapper | Done. AT-06 passes on the build Mac |
| M5 Policy gate | Done. All cases in `policy/cases.toml` pass |
| M6 FixtureApp, hostile pages, integration runner | Done. `make test-integration` runs: 19 scenarios pass, AT-17 and AT-29 included |
| M7 MCP bridge and authenticated socket | Done. AT-14 passes on the build Mac. CodeQL default setup is on, Swift included since M12 (`DECISIONS.md`, D16 and D24) |
| After M7 | Rich text refusal and the front-app guard (D17). Bringing an app forward to type: the core's routing, gate question and pre-typing check, with AT-29's scenario (D18); one typing rule for web fields (D20); the panel is M14, the stop on input M15 |
| M9 Claude Code engine | Done. AT-03 (10 of 10) and AT-13 pass on Claude Code with `make test-engine` (`DECISIONS.md`, D19) |
| M10 API-key and Ollama engines, keys in Keychain | Done. AT-24 passes on the build Mac. AT-03 on Anthropic: 10 of 10 with `claude-sonnet-5-5`. Local models are Experimental and off by default: AT-03 on Ollama was run and reported, not passed (`DECISIONS.md`, D21) |
| M11 Conformance check and per-turn limits | Done. AT-16 and AT-20 pass (`DECISIONS.md`, D22) |
| M12 Menu bar, request panel, settings | Done. AT-01 (through the panel, with a stand-in model) and AT-18 pass on the build Mac (`DECISIONS.md`, D23). |
| M13 Overlay, working indicator, `annotate`, Dry-run drawing | Done. AT-02 passes on the build Mac, with a stand-in model (`DECISIONS.md`, D24). The floating logo replaced its pill (D32) |
| M14 Consent, confirmation and bring-forward panels, hardware-only input, `TargetProbe` | Done. AT-07, AT-08, AT-19, AT-29 and Safari pass in the app with `make panel-check` on the build Mac (`DECISIONS.md`, D25) |
| M15 Kill switch: Escape twice, watchdog, stop shortcut, pausing | Done. AT-15 and the stop on input (AT-29) pass on the build Mac with the maintainer's own keys and mouse; the tap going down is a unit test (`DECISIONS.md`, D26). The spoken "stop" is M17 |
| M16 Onboarding and permission checks | Done. Three steps since D32, not yet walked by a person. The first six steps, the microphone prompt and the practice run were checked by the maintainer in the app (`DECISIONS.md`, D27). AT-28 needs a new person and a release build, so it waits for M22 |
| M17 Push-to-talk and on-device transcription | Done. AT-05 and the spoken stop pass on the build Mac with the maintainer's own voice and keys, through a Bluetooth microphone (`DECISIONS.md`, D28). To be run again with the new push-to-talk key, right Option (D29), and once with a microphone that is not Bluetooth |
| M18 Router, fast path, reading ahead, profiler | Built (`DECISIONS.md`, D30). AT-04 (`fixture/scenarios/at04-fast-path.toml`) and AT-25 (`make bench`) still to be run on the build Mac |
| After M18 | The floating logo, a plain box and a shorter setup (`DECISIONS.md`, D32), still to be tried by the maintainer |
| M19 to M23 | Not started. M8 was removed with Codex |

### Waiting on the maintainer

- **The bundle ID's domain**, before M22.

Owed before M23 (`DECISIONS.md`, D21): AT-03 once more on the local model, then remove it and stop Ollama.

Owed before M20 (`DECISIONS.md`, D12 and D28): the spoken "stop" and "cancel" in each language, and the consequential-word translations, each list marked "needs native check", and `docs/PRIVACY.md` (M23) repeating the README's line that the word list covers English first.
