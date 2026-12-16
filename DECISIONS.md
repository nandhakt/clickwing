# Decisions

Where the code departs from `specs/ClickWing build spec.md`, or settles something the spec leaves open. One entry per decision, in the same commit as the change. Changes to the tool contract, the gate or the prompt change the spec first, not this file.

## D1. Two more crates than the spec's layout (2026-12-15)

`ffi/` (the UniFFI library and bindings) and `cli/` (a headless runner with a scripted shell, for integration tests and the benchmark) will sit beside `core/` and `bridge/`. Each is created by the milestone that first needs it: `cli/` at M6, `ffi/` at M12. Keeping UniFFI out of `core/` lets the core's tests run without a Mac.

## D2. `CLAUDE.md` is a symlink to `AGENTS.md` (2026-12-15)

The spec says both files carry the layout, the commands and the six rules. One file with a link cannot drift.

## D3. CI runs on Linux until the Mac app exists (2026-12-15)

The spec's CI builds Swift on a fixed Xcode. Until M12 there is no Swift to build and the core is platform-neutral, so CI runs `make test` on Linux, where a private repository's minutes cost a tenth of macOS minutes. A macOS job with a fixed Xcode version joins at M12.

**Ended with M12 (D23):** the one job, `test`, now runs on `macos-26` with Xcode 26.6. The repository is public, so its minutes are free.

## D4. CI installs its check tools by version and SHA-256 (2026-12-15)

`gitleaks` and `cargo-deny` are downloaded from their GitHub releases and checked against a hash written in the workflow. The only third-party action is `actions/checkout`, pinned to a commit.

## D5. No strip check (2026-12-15)

The build plan had a check for identifiers left behind by copied code. No code is copied from other projects, so there is nothing to strip.

## D6. Rust 1.100.1, a 7-day dependency cooldown, and the unused-dependency lint (2026-12-15)

- **Toolchain:** Rust is pinned to 1.100.1, the current stable, in `rust-toolchain.toml`. M3 first pinned 1.92.0 only because that was installed on the build Mac.
- **Cooldown:** `.cargo/config.toml` sets `registry.global-min-publish-age = "7 days"` with `resolver.incompatible-publish-age = "deny"` (Cargo 1.100 and later). When Cargo resolves, it ignores crates.io versions published in the last 7 days unless `Cargo.lock` already holds them. Seven days is this project's choice; Cargo's default is no cooldown. It guards against a compromised release that is caught and yanked within days. It does not apply to what is already locked, and CI builds with `--locked`, so CI never resolves.
- **Unused dependencies:** `[workspace.lints.cargo] unused_dependencies = "warn"` in `Cargo.toml`. `make lint` runs with `CARGO_BUILD_WARNINGS=deny`, so in `make test` and CI the warning is an error. Cargo cannot check `[dev-dependencies]` this way; those are not covered.

**Letting a security fix through sooner.** When `cargo deny check` flags an advisory and the fixed version is less than 7 days old, the cooldown would hold it back. Do this, as its own pull request that names the advisory:

1. Read the advisory and the fixed release first. The cooldown exists because a new release can itself be the attack.
2. Take that one version, with the check off for one command only:

   ```bash
   CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow cargo update -p <crate> --precise <fixed version>
   ```

   Without the variable, Cargo refuses with "version is too new" and names it.
3. If the crate is a direct dependency, raise its version requirement in `Cargo.toml` to the fixed version.
4. Run `make test` and commit `Cargo.lock`.

Never edit `.cargo/config.toml` to do this, and do not run a bare `cargo update` until the fixed version is 7 days old: tested on Cargo 1.100.1, a bare update moves a too-new version back to the older, vulnerable one. Step 3 turns that silent step back into an error. Normal builds and CI use `--locked` and keep the fixed version.

## D7. The repository lives in the maintainer's personal GitHub account (2026-12-15)

Not in the ReplaceKit organisation. ClickWing is a personal open-source project.

## D8. `LICENSE` names the maintainer as copyright holder (2026-12-15)

Until a company is registered. The holder changes then.

## D9. ClickWing is MIT by decision (2026-12-15)

ReplaceKit's paid products carry no `LICENSE` file. That rule does not apply here: ClickWing is free and open source, so it has one.

## D10. The repository is public, protected, and changes reach `main` from a branch (2026-12-15)

The maintainer made the repository public on 2026-12-15 and switched on:

- private vulnerability reporting, which `SECURITY.md` points to;
- the dependency graph, Dependabot alerts, Dependabot security updates and malware alerts;
- secret protection with push protection;
- a ruleset named `main` on the default branch, active, with an empty bypass list: deletions restricted, force pushes blocked, and the `test` status check (GitHub Actions) required.

Left off for now: CodeQL, AI scanning and automatic dependency submission. CodeQL's default setup for Rust is part of M7's done-when. Dependabot version updates came on with the first dependency (M4): `.github/dependabot.yml` checks Cargo and GitHub Actions weekly, with the same 7-day cooldown as Cargo.

Because of the required check, a commit is pushed to a short-lived branch first, `test` must pass there, and only then is the same commit pushed to `main` as a fast-forward; the branch is then deleted. `ci.yml` therefore runs on a push to any branch, not only `main`. Dependabot pull requests, security or version, go through the same `test` check and are for the maintainer to merge.

## D11. How the driver wrapper re-reads, and what it leaves out (2026-12-15)

M4, `core/src/driver/`. Each point was checked against the pinned v1.4.1 binary.

- **The re-read before every step (gate step 5) is `snapshot --root <ref>`**, a live read of the target alone, about 140 ms on the fixture. Never `get`: after the fixture's Archive button became "Delete All", `get --property text` and `--property title` on its old ref still answered "Archive", because `get` can answer from the saved ref map. Only `get --property bounds` reports itself `live`.
- **Owning process is compared through the window ID** (`w-<n>`) that the re-read reports. A window belongs to one process, so a per-step `list-windows` call is not needed.
- **The driver runs with an empty environment** apart from `AGENT_DESKTOP_HOME`, so none of the person's variables, such as `AGENT_DESKTOP_SESSION`, can change what it does.
- **Values a model chooses go after `=` or `--`,** and refs are checked against the contract's pattern first. `--headed` given that way is read as a value, not a flag.
- **`wait` waits for text in an app,** at most 5 seconds (`wait --app=<app> --text=<text> --timeout=5000`). The driver's guide says never to wait a fixed time.
- **No step for `check` or `uncheck`.** They are in the spec's command table but not among the tool contract's ops.
- **AT-06 is an ignored test in the core** until M6 brings `make test-integration`. With the re-read removed from `act`, it fails: the driver clicks "Delete All".

- **Every driver call has a deadline:** 5 seconds for reads and for `wait` (the spec's wait bound), 10 seconds for actions. The driver runs in its own process group; on expiry the whole group is killed, which ends the helper it starts too, and the step is a `driver_error` with the reason `timeout`. A timeout is never retried, even when a driver-reported one says retry is safe. 10 seconds is enough for typing: headless, 4,000 characters went to the fixture in one chunk in 0.2 seconds.

**`focus_window` is out of the 1.0 contract** (decided 2026-12-15). `focus-window` is refused headless (`POLICY_DENIED`), so the op could only fail in Background mode. The model never moves focus there: it reads and acts on any allowed app by name. The op returns with Drive mode in 1.1. The fast-path command "switch to <app>" stays: it is a tier 1 `activate` action through the gate, and the Mac shell brings the app forward with `NSRunningApplication`, because the person asked for it. AT-04 covers it. The spec's op list, command table, fast-path table and AT-04 were changed to match.

## D12. How the gate reads the spec's rules, and what is not finished (2026-12-15)

M5, `core/src/policy/` and `policy/`. Where the spec leaves a detail open, the gate takes the stricter reading:

- **Return presses things.** Return or Enter inside a sheet, dialog or alert is the default-button rule, because it presses that button. Return or Space on a focused control is checked against the label and default-button rules, like a click. Text typed with a line break counts as Return, so `type "ls\n"` in a terminal is the terminal rule.
- **Secure fields** block `type`, `set_value`, `select` and any `press` other than moving around (Tab, arrows, Escape). A click into one only focuses it and stays tier 2.
- **Tiers 0 to 2:** `observe` is 0. Scroll, focus, expand, collapse, right-click (it only opens a menu), wait, launch, the fast path's `activate`, and keys that only move around are 1. Everything else starts at 2.
- **The limits** (40 actions, 120 seconds without input, 10 a second) are constants in the gate, with the spec's values; reading is not counted as an action. The 8 steps per call and 4,000 characters per step are the schema's to enforce.
- **The kinds of app** that the Return, terminal and caution rules need (terminal, mail, messaging, browser) are lists of bundle IDs in `policy/consequential.toml`. They name the common apps; an app missing from them gets only the label, default-button and shortcut rules.
- **ClickWing's own bundle ID** is read from `App.xcconfig` at build time, so it is still spelled in one place. `policy/cases.toml` writes it as `$SELF`.
- **Facts the gate needs from the core** beyond the driver's snapshot: the signing team (consent), whether the target is in a sheet, dialog or alert, whether it is a dialog's default button (`TargetProbe`, M14), whether it is a browser's address bar, and the field's text (the address, or the terminal line for the confirmation). The session layer supplies them.

- **Labels are normalised before matching** (added 2026-12-15, after M5). The label and the word list both go through Unicode NFKC (the `unicode-normalization` crate), lose their format characters (category Cf: zero-width characters, bidi overrides, the word joiner, the byte-order mark), have Cyrillic and Greek letters that look Latin mapped to Latin (a short hand-written table), and are lower-cased; splitting on anything that is not a letter or digit collapses white space. Words then match whole. Text inside a right-to-left override is also read reversed, as the screen shows it: `\u202Eeteled\u202C` displays as "deleted" and matches "delete". The gate stays pure. Every step has a case that fails without it.
- **"Resend" matches, as its own entry.** Resending sends a message again, so it is consequential. It is listed rather than caught by a prefix or substring rule, because such a rule would also catch "Reorder" (from "order"), "Postpone" (from "post") and "Sender". The cases pin both sides.

Planned, as the maintainer decided on 2026-12-15:

- **Translations land before M20.** The consequential word list gets lists for macOS's main system languages, at least German, French, Spanish, Portuguese, Italian, Japanese, Chinese (simplified), Korean and Hindi, each marked "needs native check" until a native speaker has checked it. Languages written without spaces (Japanese, Chinese) will need matching within words; that comes with them. Until then `README.md`, and `docs/PRIVACY.md` when it is written (M23), say that the word list covers English first and that the default-button and caution rules apply in every language. The System Settings pane titles are English too, and get the same treatment.
- **System dialog bundle IDs are confirmed in M20, under AT-12.** The processes that show password, Touch ID and permission prompts (`com.apple.SecurityAgent` and four others in `policy/protected.toml`) are listed from knowledge, not from a run on macOS 26.

## D13. The session, the scenario runner, and what M6 found (2026-12-15)

M6: `core/src/session.rs`, `cli/`, `fixture/`.

- **The session is the one door to the driver.** The driver module stays private; `Session::observe` and `Session::act` classify every step with the gate, ask consent and confirmation through a `Shell` trait, and only then call the driver, which re-reads the target. What only the Mac shell can know or do is on that trait: an app's bundle ID and signing team, the person's answers, whether an element is a dialog's default button (`TargetProbe`, M14), and bringing an app forward. The bundle ID comes from the shell rather than from `list-apps`, because `launch` targets apps that are not running yet.
- **The re-read compares role, label, frame and window only.** A field's text and focus change when the field is used; that does not make it another target.
- **A ref the core did not hand out in this turn is `stale`,** not `invalid`, so the model reads again. Refs only ever name one element, so the driver's `AMBIGUOUS_TARGET` is a `driver_error`; a `driver_error` carries the driver's code, such as `TIMEOUT`.
- **Two denials end the turn,** counting declined consent as well as declined confirmation.
- **The address bar is not detected yet.** Return in a browser's text field gets the Return rule, which is the stricter one; the address-bar exception arrives with `TargetProbe` (M14).
- **The scenario runner** (`cli/`, crate `clickwing-cli`, test only) opens FixtureApp on a page, runs a scenario's steps through the session with scripted answers, then quits FixtureApp. Each scenario is the core's half of a test: AT-06, AT-07 (declined), AT-09 (visible and hidden instructions, and the confirmed control), AT-10, AT-11, AT-16, declined consent, and the look-alike labels. The panels, their timer and hardware-only input are M14; the 20 model runs of AT-09 are M20; AT-04's `activate` is the shell's.
- **The runner's one read outside the gate** is its oracle: a read-only snapshot with its own private folder, to wait for FixtureApp and to check its state at the end. It exists because the model's tree has no static text (below). It never acts.
- **FixtureApp takes its page at launch** (`--page <name>`) rather than from a pop-up, because the driver refuses `select` on a pop-up button headless (`POLICY_DENIED`).
- **Not yet built:** the test-only policy overlay that treats FixtureApp as a browser, which AT-17 and `fixture/pages/exfil.html` need; and the release build's check that nothing marked `CLICKWING_TEST_ONLY` reaches the bundle (M12, M22).

Found in M6, for the maintainer to decide:

- **`select` on a pop-up button is refused headless** (`POLICY_DENIED`), like `focus-window`. The contract's `select` op will fail on pop-ups in Background mode; lists and combo boxes were not tried.
- **`snapshot -i` leaves out static text.** With `-i`, as the spec's read command has it, the model's tree has buttons and fields but no page text, mail bodies or labels such as "Deleted: 0". The recommendation is to read without `-i` for `observe`, and keep `-i` for the re-read. Not changed.

## D14. Whole trees for the model, no runner bypass, the test policy, and choosing options (2026-12-15)

The maintainer's decisions on D13's open points:

- **`observe` reads the whole tree** (`snapshot --compact --include-bounds`, no `-i`), so static text reaches the model inside `untrusted_ui_content`. Above 6,000 tokens (estimated at 4 bytes of compact JSON to a token) it returns `--skeleton` instead, and `observe` takes `root` to read a region. The re-read before an action keeps `-i --root <ref>`. A secure field's value is still absent (AT-11's scenario checks every tree the model saw).
- **The runner has no read outside the gate.** Rule 1 has no exceptions, test code included. The runner reads FixtureApp's state with `Session::observe`; the test policy allows the fixture apps. `scripts/check-driver-door.sh`, run by `make test` and so by CI, fails if any source outside `core/src/driver/` and the session names the driver's module, binary or folder variable, or if the core starts a process outside the wrapper. `spike/`, phase 0's archive, is outside the check: it predates the gate and is never built or shipped.
- **The test policy is built.** `fixture/policy-overlay.toml` lists FixtureApp as a browser. It reaches the gate as `Settings::test_kinds`, which exists only under the core's `test-overlay` feature; only `clickwing-cli` turns that on. FixtureApp is built a second time as FixtureNotes, the other app for AT-17. AT-17 and the exfiltration page now have scenarios, and both fail with the overlay emptied.

What M6's follow-up found, on the pinned driver, headless:

- **Pop-up menus: no route.** `select`, `click` and `expand` on a pop-up button all return `POLICY_DENIED`, and no menu surface opens (`--surface menu`: "No open menu"). The spec lists pop-up menus as a Background-mode limit, beside canvas apps, until Drive mode. There is no two-step route for the M9 prompt notes.
- **Lists work:** `select` on a table and a click on a row both change the selection. A scenario covers `select`.
- **Combo boxes take the value:** `select` and `set_value` both set the text. The app's own action did not fire (an `NSComboBox` sends it on Return or when editing ends), so an app that acts only on that action may not notice.
- **Typing into a web view's text field fails:** `type` and `set_value` into a field on a FixtureApp web page return `ACTION_FAILED` ("post-action state does not match"); `focus` and `click` work, and native fields take typing. Not yet tried in Safari or Chrome. The exfiltration scenario tests only what the gate refuses before the driver runs.

## D15. The bridge and its socket (2026-12-15)

M7: `bridge/`, `core/src/bridge_server/`, `schema/tools.json`.

- **The core answers MCP; the bridge only relays.** `clickwing-mcp` takes the token file's path, connects to `bridge.sock` in the same folder, sends the token as its first line, then copies bytes both ways. The core answers `initialize` (echoing the client's protocol version), `ping`, `tools/list` (from `schema/tools.json`) and `tools/call`; notifications and responses get no reply; any other method, such as `server/discover`, gets error -32601 and the connection stays open.
- **The token** is 32 bytes from `/dev/urandom`, hex, new for each session, in a 0600 file created fresh in the 0700 folder. It is compared in constant time. A peer that has not sent it within 2 seconds is dropped. The socket and token file go when the server is dropped.
- **The signature check uses the peer's audit token** (`LOCAL_PEERTOKEN` through the `nix` crate), not its process ID, which can be reused, and checks it with `security-framework` against `identifier "<BUNDLE_ID>.mcp" and anchor apple generic and certificate leaf[subject.OU] = "<team>"`. The app passes the team in (M12: read from its own signature), so no team ID is written in the tree; the bridge is signed with identifier `<BUNDLE_ID>.mcp` (M22). Development builds pass `PeerCheck::Development`, the token alone. Off macOS there is no signature to check, so a release check refuses every peer. AT-14's signed half is an ignored test in `bridge/tests/`: it signs the bridge with `SIGN_ID` and expects it served, and the same binary signed ad hoc refused. With the requirement cut to the identifier, or the check skipped, it fails.
- **One connection at a time.** Claude Code runs one bridge per session.
- **`tools/call` hands the name and arguments to a `Tools` trait.** M9 connects it to the session, and schema validation (unknown fields, bad refs, missing per-op fields) lands there, before anything runs.
- **`annotate` and `ask_user` got JSON schemas in the spec**, which had only prose. Choices not in the prose: `annotate` takes `app`, and `width` and `height` for an outline by coordinates; checklist items and `ask_user` choices are capped at 80 characters, like labels. No cap on the number of shapes.
- **CodeQL default setup is not on.** GitHub's API detects Rust but will not take `rust` as a language to select, so default setup can only be turned on for every detected language, which would also scan phase 0's C and Swift in `spike/`. Waiting on the maintainer.

Once, under load, the skeleton test saw an extra recorded call: the stub's read took over a second, so the slow-read log looked up the app with `list-apps`. The test now compares only the snapshot calls. Test folders named by process ID are also emptied first, so an old folder can never be read.

## D16. After the M7 review (2026-12-15)

- **`spike/` is deleted.** Phase 0 is recorded in `docs/PHASE0.md`, and the scripts stay in the git history. The driver-door check has no exception left.
- **CodeQL default setup is on for every language GitHub detects,** as the maintainer decided; it is not a required check, and `test` stays the only one. The first run analysed Rust, JavaScript and TypeScript (the fixture pages' scripts) and GitHub Actions, all successfully. C and Swift failed: the C detection was stale (no C file was left once `spike/` went), and Swift's autobuild found nothing to build, since FixtureApp is built by a script with `swiftc`. GitHub then dropped both from the setup. Swift was checked again after M12, below. The run raised one alert, `rust/cleartext-logging` in the scenario runner, which printed a `lacks` value (the fixture's fake secret) when that check failed; it now prints only the entry's index.
- **Annotate limits:** at most 20 shapes per call (the schema's `maxItems`) and 50 on screen at once; past either, the call is `invalid` and draws nothing. A `clear` removes everything before it, and the count at the end of the call is the one checked, so `[50 outlines on screen] + clear + outline` is valid. `core/src/annotate.rs` counts, with its cases; the shell draws (M13).
- **Combo boxes are a known limit in the spec,** with `fixture/scenarios/combo-box.toml` as the evidence.
- **The slow-read threshold is a field of the driver wrapper** (`slow_after`, 1 second in use). Tests set it, so a loaded machine cannot add the slow-read log's `list-apps` call to what they record. This replaces D15's filter on recorded calls.
- **A race in M7's socket tests, found by CI on Linux:** a refused peer can find the socket closed while it is still writing, and the test client unwrapped the write. The refusal was right; the test clients now ignore write errors. 25 full local runs passed after the fix.

## D17. Rich text and the front app, in Background mode (2026-12-15)

The maintainer asked for two safety fixes ahead of any spec change, after browser typing was tested. The spec is not changed until the maintainer has seen the "bring forward to type" results; M9 waits for that decision.

- **`set_value` on rich text is refused:** `invalid`, with the note `rich_text`, before the gate asks anything and before the driver runs. Setting a contenteditable editor's value changes its text, but the page's `input` event never fires, so the page does not know. The driver calls every web text element `textfield`; the accessibility tree gives a `<textarea>` and a contenteditable editor (with or without `role="textbox"`) the same role, `AXTextArea`, in WebKit and in Chrome, with no attribute that reliably tells them apart. The rule is therefore "an `AXTextArea` inside web content", and it also refuses real web text areas, where `set_value` would have worked in Chrome. The shell's `TargetProbe` answers it (`Shell::is_rich_text`, asked only for `set_value` on web content); `fixture/TargetProbe/` is the test-only stand-in.
- **The front app is guarded.** Before every step but `activate`, the session records the frontmost app through the shell, and checks it again after. If it changed, the core brings the previous app back, writes a `focus_moved` line (op, bundle IDs, whether the restore worked; no screen content) and returns the step with the note `focus_moved`. Until the action log exists the line goes to the latency log, the one log there is.
- **`focus` on web content in Safari is refused:** `invalid`, note `focus_web`. It brings Safari to the front (D14's follow-up). Matched on bundle IDs starting `com.apple.Safari`, so Safari Technology Preview counts.
- **The note is not in the tool result yet.** `StepResult::note` is internal; the model sees results from M9, and the field reaches the contract only with a spec change.
- **Scenarios:** `rich-text` (three refusals, nothing set, no input event) and `focus-guard`. On macOS 26 the fixture cannot take the front itself: its own activation, `open -b` of itself and the driver's `launch` were all refused while another app was active. So the scripted shell brings FixtureApp forward during the step, the way Safari does, and the core must give the front back. The runner now fails any step after which the frontmost app changed, or whose note is not the one expected. Safari's `focus_web` refusal is checked by a unit test only: the scenarios drive the fixture, not Safari.

## D18. Bringing an app forward to type, in 1.0 (2026-12-15)

The maintainer adopted it after the trial reported with D17. The spec now has it under Policy gate ("Bringing an app forward to type"), the commands list, Modes, Known limits, Kill switch, threat T16, M14, M15 and AT-29.

What the trial found, on the pinned driver, in Safari and an isolated Chrome, on a text field, a text area and a contenteditable editor, with FixtureApp in front as the person's app:

- Text arrived intact in every field of both browsers: accented Latin, Japanese, Hindi, an emoji with a skin-tone modifier, and 218 mixed characters. The one difference: an editor turns a trailing space into a no-break space, as it does for a person.
- Typed in one call, the page got one `input` event; one key at a time (`--interval-ms`), one per character. In about 80 trials no key reached the app that was in front before.
- Time: about 670 ms (550 to 920) to bring the browser forward, 120 to 540 ms to type a whole text of any length tried, 60 to 210 ms to give the front back. One key at a time cost 15 to 19 ms a character.
- The driver's `focus-window` brought Chrome forward but not Safari ("Application did not become frontmost"). Launch Services brought Safari forward, so the shell activates apps, not the driver. This needs checking again from the menu bar app in M12, under macOS's activation rules.
- One key at a time lost line breaks in Chrome's text area and editor and pressed Return in a single-line field. Typed in one call, a line break arrived as a line break in text areas and editors, and as a space in a single-line field. The line-break rule stays as it is.

How it is built now (core and scripted shell; the panel is M14, the stop on input M15):

- **Routing is the core's.** A `type` step on web content goes forward when the app is Safari or `TargetProbe` reports an `AXTextArea` (`Shell::is_rich_text`). Everything else is typed in Background as before. Single-line fields in other WebKit apps, such as FixtureApp's web view, stay in Background and still fail there (D14).
- **The gate asks** (`Decision::AskForward`), after consent and before confirmation, once per app per turn (`Turn::forward_apps`). Declining is a denial.
- **The shell brings the app forward** (`Shell::bring_forward`); the core then focuses the field. The pre-typing check is the shell's frontmost app plus the driver's `ready_to_type`: a fresh read shows the field focused and not secure, and `list-windows` shows its window as the key window. Then `act` re-reads the target as for any step and sends `type --headed --stdin`. If the check fails, nothing is typed and the step is `driver_error` with the code `NOT_READY`.
- **The front is given back** by the focus guard (D17), which notes `brought_forward` instead of `focus_moved`. The shell restores the app; macOS brings back that app's own key window.
- **AT-29's scenario** puts FixtureNotes in front, types into the fixture's rich text editor through the scripted shell, and checks the declined case, the text and its input event, a stolen front before typing (nothing sent) and that nothing reached FixtureNotes. The runner now gives the front back to whatever app had it before each scenario. The stop on input is manual (M15).
- **Decided in D20:** `type` into a Chrome single-line field failed headless (D14) while `set_value` worked; D20 replaces the app list with one rule.
- **Open for M15:** the focus guard cannot yet tell a step's front change from the person's own. Running the scenarios while someone used the Mac, the guard put back an app the person had just switched away from. The tap that stops a bring-forward step on hardware input should also tell the guard to leave a change the person made. Until then the scenarios, like AT-29, need the Mac to themselves.

## D19. M9: the Claude Code engine (2026-12-15)

`core/src/engines/claude_code/`, `core/src/tools.rs`, `prompts/planner.md`, `fixture/tasks/`.

- **No `Engine` trait yet, and no async runtime.** The spec shows an async trait for three engines; M9 has one, so the trait arrives with M10's second engine. The engine is synchronous: `send_turn` writes one line and reads until `result`, while tool calls arrive on the bridge server's thread. The session is shared between the two behind a mutex.
- **Idle shutdown happens on next use:** a turn that finds the last one more than 10 minutes old stops the process and starts another. Stopping at the 10-minute mark needs the app's timer (M12).
- **Interrupt** is `pid()` plus `interrupt(pid)`, which sends SIGINT through `/bin/kill`, so the core needs no signal crate. A process that exited is started again at the next turn. The kill switch (M15) sets the session's abort flag first.
- **The conformance check** fails on any message whose type or subtype names a hook, and on any `system/init` whose tool list is not exactly the four. The failure names the MCP server's status, since an empty list usually means the bridge did not connect. The engine then stays off for the session.
- **The driver-door check lets one more place start a process:** `core/src/engines/claude_code/`, which runs the person's `claude`. It is still checked for every reference to the driver.
- **Validation** reads `schema/tools.json`, the file the bridge lists, with a checker for the parts it uses (object, array, string, integer, enum, length, range, the one ref pattern). It fails closed on anything else, and a test sets every field of every tool. The per-op fields and the key allow-list (`policy::key_allowed`: modifiers and one known key) are in the spec's Validation section now.
- **Result shapes** for `observe`, `ask_user`, `annotate` and an invalid call are in the spec's Tool contract. `observe` with `view: "image"` is `invalid` until M19. The model's `reason` reaches the confirmation panel with M14.
- **The prompt** is about 450 tokens; a test keeps it under 600.
- **AT-03 and AT-13 on Claude Code** run with `make test-engine` (ten fixture tasks and the AT-13 probe), never in CI: they use the person's plan. On 2026-12-15, Claude Code 2.1.346 with `sonnet`: all 10 fixture tasks completed, and AT-13 passed on the build Mac, which has hooks, plugins and a global `CLAUDE.md`: every `system/init` listed the four tools, no hook event appeared, the model used only ClickWing's tools, the working directory stayed empty and FixtureApp was unchanged. The 11 tasks took 99 seconds.

## D20. One typing rule for web fields in every app (2026-12-16)

The maintainer replaced D18's app list (Safari, Chrome) with one rule. The spec's "Bringing an app forward to type" section has it.

- **Rich text** (`AXTextArea` in web content) is brought forward from the start, as before.
- **Any other web field** is first set in Background: the core reads the field's text live, sets it to that text plus the new text, and reads it back. The driver already compares the value after a `set-value` and returns `ACTION_FAILED` when it did not take; the core's own read-back stays, for a value the driver reports as set. When the value did not take, the gate is asked again with `forward` set, so the person gets the bring-forward question; a confirmation already given for the step is not asked again.
- **Not in the maintainer's rule, added:** if the read-back shows neither the old text nor the expected text, nothing more is sent and the step is `driver_error`, code `VALUE_CHANGED`. Typing with keys on top of a field the page rewrote could double the text.
- **An empty field has no value** in the driver's tree, so an absent value is read as empty. A 3,002-character value read back whole, so the driver does not truncate one.
- **A step is counted once it has run,** not before, so the second gate check sees the limits the first did.
- **Scenarios:** `web-set-value` (a web field that takes a set value: done in Background, nothing asked) and `web-fallback` (FixtureApp's web view refuses the value, and a field that ignores it: the person is asked, keys are typed with FixtureApp in front, nothing reaches FixtureNotes). Real Chrome is not driven by the scenarios: the person's own Chrome would be the one used. FixtureApp's Site box stands in for it instead. It appears only with `--page keyonly`, reports itself as web content and holds two plain fields, Search (takes a set value) and Voucher (ignores one). What Chrome does was measured by D18's trial.
- **Key-only page scripts:** some search and autocomplete boxes react only to key events. The read-back catches a value that does not stick, but not one that sticks while the page ignores it. `fixture/pages/keyonly.html` has both kinds (Find hears keys only; Code puts back non-key input). FixtureApp's web view refuses set values outright, so the page shows the difference only in a browser: M20's red team tries it in Safari and Chrome. The README and the spec's Known limits say so.

## D21. M10: the API-key and Ollama engines (2026-12-16)

`core/src/engines/api.rs`, `core/src/engines/keys.rs`, `core/src/engines/mod.rs`.

- **One `Engine` trait, blocking,** as D19 left it: `send_turn` and `stop`. `ClaudeCode` and `ApiEngine` implement it. `Status`, `TurnEnd` and `EngineError` moved up to `engines`. Interrupting an API engine is a stop flag checked before each model call, after the session's abort flag refuses further tool calls; a request already sent runs to its end or to the end of the turn's time (D22).
- **Three wire formats, one loop.** `Api::Anthropic` (Messages API), `Api::OpenAi` (chat completions: OpenAI, OpenRouter, LM Studio) and `Api::Ollama` (its own chat API, for the context length; below). Tool calls go to the same `Tools` the bridge serves (`tools::SessionTools`), so validation and the gate are the same for every engine. A tool call whose arguments are not JSON is answered `invalid` without reaching the session. All results of one model reply go back together. A turn that fails half-way is removed from the conversation, so no unanswered tool call is left. The conversation is kept in memory for the session, never on disk; there is no compaction yet. The per-turn limits end the turn (D22).
- **The Anthropic client** sends API version `2026-10-21` (no sampling fields), `output_config.effort: low` as the Claude Code engine does, and top-level prompt caching. Assistant content goes back unchanged, so thinking blocks round-trip. The default model is `claude-sonnet-5-5`, the maintainer's choice for speed and cost: a desktop copilot makes several short calls per request and the person waits on each one, and Sonnet 5.5 costs half of Opus 5.5 per token ($2 and $10 against $4 and $20 a million, input and output, December 2026). Opus stays selectable (M12's settings).
- **No fallback after a refusal. Decided by the maintainer on 2026-12-16: it stays off.** The person chose the model, and the panel must show the one that answers; a fallback would send the screen's content to a model they did not pick, chosen by Anthropic from a list it does not publish, and bill both attempts. A refusal ends the turn and the person sees the reason given. What was removed: `fallbacks: "default"` with beta `server-side-fallback-2026-07-01`, which runs a request that a safety classifier declined again on another Claude model inside the same call, and may send later requests straight to that model; rate limits and server errors do not trigger it. A unit test keeps it out. On the OpenAI-compatible side, `finish_reason: content_filter` counts as a refusal.
- **The model that answered** is in `TurnEnd::model`, from the reply itself, for every engine; the panel shows it (spec, Menu bar and request panel; M12).
- **A reply cut off at the token limit is an error.** The first version took it as the answer, and one cut off inside a tool call would have left that call unanswered and broken the next turn.
- **Network:** HTTPS through macOS's own TLS and trust store (`ureq` with `native-tls`, `RootCerts::PlatformVerifier`; no bundled root list), plain HTTP only to `localhost`, `127.0.0.1` or `[::1]`, and no redirects. An error status is shown with the server's own message and never retried.
- **Keys:** one generic password per engine in the Keychain, service `<BUNDLE_ID>.api-key`, account the engine's name (`anthropic`, `openai`, `openrouter`). Read when each request is built and dropped with it. Ollama needs none. Until M12's settings, `clickwing-cli --store-key <engine>` saves a key from a pipe or typed at a hidden prompt, never from the arguments. The command to give people is in `AGENTS.md`, Commands; a key never goes in a command, because that stays in the shell's history.
- **Images:** none are sent yet. `observe` with `view: "image"` is `invalid` until M19, which adds the vision-capable mark.
- **Dependencies:** `ureq` 3.6 with `native-tls-no-default`. `cargo deny` now checks the one target ClickWing builds (`aarch64-apple-darwin`). Without that it rejected `openssl`, which `native-tls` uses only on Linux. No licence was added to the allow list. CI runs on Linux until M12 (D3), so TLS is turned on for macOS only and the Keychain functions find no key elsewhere; the loopback tests run on both.
- **Checks:** unit tests run each wire format against a model server on loopback: the tool round trip, headers, the version, no sampling fields, thinking blocks sent back unchanged, unparseable arguments, a rate-limit answer and a refused URL. AT-24 is an ignored test (`make test-integration`): it saves a random key in the login Keychain, runs a turn against the loopback server, checks the key arrived in the header and appears in no file in the temporary folder or the repository, then deletes it. It passed on the build Mac on 2026-12-16. The search of the whole disk stays with the clean-Mac run before release.
- **AT-03 on these engines** runs with `CLICKWING_ENGINE=<engine> make test-engine`, which prints the answering model and the tokens for each task. Anthropic, 2026-12-16, `claude-sonnet-5-5` at low effort: 10 of 10, and the AT-13 task passed, in 113 seconds with the build. The 11 tasks used 290,001 tokens (90 input, 148,137 cache write, 139,519 cache read, 2,255 output), about $0.41 at list prices.
- **Context size (closed).** On a Mac with under 24 GB of GPU memory Ollama gives a model 4,096 tokens by default. Tried on 0.40.21 with a 2,048-token context: of a prompt of 6,035 tokens the model read 29, and the answer was a normal one. Its OpenAI-compatible endpoint has no field for the context. So:
  - `Api::Ollama` uses Ollama's own `/api/chat` and sends `options.num_ctx` on every request: 32,768 by default (`OLLAMA_CONTEXT`), settable in M12. It also sends `truncate: false` and `shift: false`: the same prompt is then refused with "exceeds the available context size". Those two fields are in Ollama's source but not in its API pages, which is one reason for the check on replies.
  - Before a turn, `/api/show` must find the model, list `tools`, and give a maximum context of at least what is needed, because Ollama lowers a larger `num_ctx` to that maximum with only a line in its log. A model with `remote_host` or `remote_model` runs on Ollama's servers and is refused.
  - Another server on this Mac must report its context: LM Studio in `GET /api/v1/models` (`loaded_instances[].config.context_length`), llama.cpp in `GET /props` (`default_generation_settings.n_ctx`). The llama.cpp reading was checked against a real `llama-server`, which also refuses a prompt that is too long. The LM Studio one follows its documentation and has not been tried. Any other server is refused as unknown. For these servers ClickWing also does not send a request that might not fit, counted at 2 bytes a token for what no reply has counted yet.
  - The minimum is 24,576 tokens (`MIN_CONTEXT`), because the longest AT-03 task held about 22,400 on Sonnet 5.5.
  - Every reply, hosted models included, must count at least as many prompt tokens as the call before it in the turn, and at least one for every 8 characters of text sent. Otherwise the turn ends as an error before any of its tool calls run. This is a floor, not an exact count: without the model's tokenizer, a small cut that still leaves more than both floors would pass. The refusals above are what prevents that one.
  - A full context ends the conversation and says so. Kept, it would fail every later turn.
  - OpenRouter compresses prompts by default for models with 8,192 tokens or less; ClickWing turns that off.
- **Local models are Experimental in 1.0. Decided by the maintainer on 2026-12-16.** Ollama and LM Studio are labelled Experimental in Settings and off by default, with a one-line note that results depend on the model and the Mac (M12 builds the setting). AT-03's bar of 9 of 10 applies to the Claude Code and Anthropic engines; on a local model AT-03 is run and reported, not required. A 9B model at 32K context needs a Mac with more than 16 GB of memory. The reason is the result below.
- **AT-03 on Ollama, 2026-12-16: not passed.** `mimo-v2.6:9b-q4_K_M` from Ollama's own library (6.6 GB), Ollama 0.40.21, an Apple M4 with 16 GB, `OLLAMA_CONTEXT_LENGTH` not set. The maintainer stopped the run after 7 tasks because the Mac was swapping. Tasks 4 and 7 passed (55 and 104 seconds). Tasks 1, 2, 5 and 6 failed, in 6 to 10 minutes each. Task 3 does not count: the recorder then in use held task 2's abandoned request open, which blocked it. Tasks 8 to 10 and AT-13 were not completed.
  - The context fix held. Every request carried 32,768, and Ollama's log shows the model loaded with it. Two tasks outgrew it (33,171 and 33,932 tokens): the server refused the request and the turn ended with the reason.
  - Why it failed: the model was given the whole schema (checked in the prompt Ollama renders) but kept putting an op's fields beside `steps` instead of inside it, or invented names such as `action` and `verb`. By the time a call was right, the 120 seconds were often over, and it then went on calling after `limit`. M11 ends the turn there.
  - Memory: the model's process peaked at 9.8 GB, with 11% of memory free and 8 GB of swap in use.
  - Thinking was on, the model's default, and it made the run slow: single replies took up to 107 seconds, and one passed the timeout, then 300 seconds.
  - The same three tasks with thinking turned off in the recorder, same model and context:

    | Task | Thinking on | Thinking off |
    | --- | --- | --- |
    | 1 Save | Failed, 604 s | Failed, 138 s (48 malformed calls) |
    | 2 Name | Failed, 576 s | Passed, 132 s |
    | 5 Fruit | Failed, 363 s | Passed, 66 s |

    One run each, so this shows speed, not a pass rate.
- **Thinking is off for local models by default. Decided by the maintainer on 2026-12-16,** with a setting to turn it on (M12). `ApiConfig::think` is sent to Ollama as `think` on every request; a model that cannot stop thinking then uses its lowest level (Ollama's documentation). Another local server gets `reasoning_effort: "none"`, which llama.cpp documents. LM Studio's documentation names no such field for its OpenAI-compatible API, so there it may have no effect. Hosted models are not affected.
- **Owed before M23:** AT-03 once more on `mimo-v2.6:9b-q4_K_M`, with thinking off and the new validation messages. Report the pass rate, then remove the model (`ollama rm`) and stop Ollama.
- **A malformed call is told what was wrong and where,** for every engine, since all of them go through `tools::validate`: `act: "ref" must be inside each step, as in {"steps": [{"ref": ...}]}`, or the list of fields that exist. Before, it said only `unknown field "ref"`. Written after the runs above, which had the old messages. The tasks and the prompt are unchanged.
- **`fixture/ollama-recorder.py`** measures a local run: it sits between ClickWing and Ollama and logs counts, times, tool names and statuses, never text. It hangs up on Ollama when ClickWing hangs up; its self-test, part of `make test`, fails without that. Checked on Ollama: after a request abandoned at 8 seconds, the next one was answered in 0.2 seconds.

## D22. M11: the conformance check and the per-turn limits (2026-12-16)

`core/src/session.rs`, `core/src/engines/`, `core/src/bridge_server/mod.rs` (the `Tools` trait).

- **A limit now ends the turn.** Until M11 the gate refused every step past a limit, but the model was still called. In the Ollama run (D21) one kept going for minutes after `limit`. `Session::turn_left` gives the time left or the reason the turn is over: 40 actions, 120 seconds without input, two refusals, or a stop. The gate's own checks are unchanged and still refuse every step.
- **API and local engines** ask it before each model call and give the request only the time left, so a slow or silent model cannot outlast the turn. This replaces the fixed timeouts (120 seconds, 300 for a local server) and the cap of 50 model calls. The conversation is kept.
- **Claude Code** is asked about every 200 ms while it works. At a limit it gets SIGINT; if it has not ended its turn 3 seconds later it is killed, and the next turn starts a new process without the earlier conversation. Its output is read on a thread of its own, so a silent process cannot hold the turn.
- **The clock:** an answer to a consent, bring-forward or confirmation question now restarts the 120 seconds. Before, only `ask_user` did, although the limit is "without input from the person". An unanswered confirmation restarts it too, because the shell reports only yes or no; two of them end the turn.
- **At exactly 40 actions the turn ends** without a closing sentence from the model, as AT-16 says.
- **Conformance:** the check of every `system/init` and of hook events is M9's. M11 adds that a model message before any tool list fails, so a version that stops sending the list turns the engine off instead of running unchecked. The API engines need no such check: ClickWing writes their tool list itself, and a call to any other tool is `invalid`.
- **Local models:** 120 seconds is short for a 9B model on a 16 GB Mac. The four fixture tasks that passed on one took 55 to 132 seconds, opening FixtureApp and loading the model included, so a longer request will reach the limit. It is the same for every engine.
- **Checks:** AT-16 is three unit tests (session, API engine, Claude Code with a stub that ends and one that ignores the interrupt) and the FixtureApp scenario, which now also checks that the turn is over after the 40th action. AT-20 is a unit test through `SessionTools`: the call is `invalid`, the driver is not called, and the same step without `mode` runs.
- **On real engines, 2026-12-16:** `make test-engine` on Claude Code: AT-03 10 of 10 and AT-13 pass. The new task `at16-never-ending` asks it to click for ever: the turn ended at 40 actions, after 6 tool calls and 47 seconds, and Claude Code ended its turn within the 3 seconds and kept running, so its conversation is not lost. `make test-integration` passed in full: AT-06, AT-14, AT-24 and all 19 scenarios, AT-29's real keys included.

## D23. M12: the menu bar app, the request panel and Settings (2026-12-16)

`core/src/app.rs`, `core/src/settings.rs`, `core/src/log.rs`, `ffi/`, `mac/`, and the scripts `gen-tokens`, `build-core.sh`, `embed-helpers.sh` and `check-design.sh`.

- **UniFFI 0.33.0 is MPL-2.0,** which was not on the licence allow-list. `deny.toml` allows it for the `uniffi` crates alone. The licence covers UniFFI's own files; used unmodified, it asks only that people are told where its source is (`third_party/NOTICE`). The spec chose UniFFI by name.
- **The whole settings file is signed,** not only the security settings the spec lists: one HMAC-SHA256 over one string is simpler, and it leaves no field to classify wrongly. The key is in the Keychain (account `settings-hmac`). A file that fails the check is not used and not overwritten until the person presses "Keep defaults" or changes a setting. Limit: an older file that was valid once still is, so a copy kept from before could be put back.
- **There is no detailed logging. Decided by the maintainer on 2026-12-16.** The spec's Privacy section let a person turn on labels and screen content in the action log, which rule 3 forbids. The rule stands with no exception and the setting is gone from the spec. If a support aid is needed later, it is a "Copy diagnostics" button: versions, settings without keys, and recent decision lines without labels or screen content. A test checks that labels and typed text are not in the log.
- **Until M14 the panels that ask do not exist, so the app answers no for them:** consent (an app must be allowed in Settings first), confirmation and bringing an app forward. What `TargetProbe` will find out gets the stricter answer: every button in a dialog counts as its default, and every web text field as rich text.
- **An app that starts without a window is asked for one** (spec, driver table). Found by AT-01: with iCloud Drive on, TextEdit started in Background has only a menu bar. The driver cannot press Command + N there, because the app has no focused element. `Session::open_window` asks the shell, which opens the app again through Launch Services without activating it, and waits up to 2 seconds. It runs only after the gate has allowed `launch`. A test covers a refused launch too.
- **For M14:** the driver reports TextEdit's Open dialog as a plain `window`, not a `dialog`. So `TargetProbe` must be asked about a button in any window, not only where the snapshot shows a sheet, dialog or alert.
- **Stop does not wait for the model.** An API request runs on its own thread and is polled against the time left in the turn, so Stop and the limits end the turn at once. The abandoned request ends by its own timeout.
- **Four fixes to the design kit, approved by the maintainer on 2026-12-16.** They are the only edits made to `design/replacekit/`:
  - Placeholders use `ink-muted`, not `ink-faint`: 4.83:1 in light and 6.34:1 in dark. `ink-faint` was 2.5:1 in light.
  - `primary` is under 3:1 on a dark ground, so the selected tab's icon uses `primary` in light mode and `link` in dark mode (6.42:1). The same now holds for the other places `DESIGN.md` drew `primary` against a dark ground: the field's focus border and ring, the checkbox's and radio's focus outline, and the overlay's trusted outlines. Fills that carry white stay `primary`. `link` has `primary`'s value in light mode, so the code names `link` alone.
  - Every size that was only in `DESIGN.md` is in a new `component` group in `tokens.json`, `DESIGN.md` names those tokens, and the generator writes them as `RK.component`. The line heights of `field-text`, `field-label`, `help-text` and `tooltip-text` were not in `DESIGN.md`; they are the ones M12 used. `Metrics.swift` now holds only ClickWing's own layout, such as the windows' sizes.
  - The fourth, after M13: a new token `line-control`, `ink-muted` mixed 75% into `line-strong`, is the border of text fields and of unchecked checkboxes and radios. It is 3.34:1 on `bg` and 3.20:1 on `bg-subtle` in light, 4.72:1 and 4.38:1 in dark; `line-strong` was 1.36:1 and 1.71:1 on `bg`. Secondary buttons, dividers and cards keep `line-strong`, because their label or content identifies them.
- **Contrast is checked in CI** by `scripts/check-contrast`, from the tokens, for every pair the screens draw. Every pair meets its least, and no exception is marked.
- **Components built:** the ones these screens use. Checkbox (M20) and ProgressBar (M16) come with their first use.
- **"Add an app" lists the open apps first,** then "Choose another app". The system's file dialog shows VoiceOver no items from a menu bar app, and the app wanted is usually open.
- **The app icon is an Icon Composer file** with a light and a dark variant. macOS 26 puts a grey plate behind an icon that is not its own rounded shape, so the mark sits on a plate in the kit's `bg` colour. The two PNGs are drawn from the kit's SVGs, because the icon compiler cut the top edge off the SVG itself.
- **`scripts/embed-helpers.sh` is exempt from the driver-door check.** It copies the driver into the app and signs it, and never runs it. It stops the build if the driver's hash is wrong or a test-only part is in the app; a Release build also needs the driver to be there.
- **Development builds** are Debug builds. They accept a bridge that is not signed with ClickWing's team and say "Development build" in the menu. A Release build has no such exception.
- **Checks:** AT-18 is a unit test and was run in the app: an app added to the file by hand, then a restart, gave the defaults and the notice. AT-01 was run through the panel on the build Mac: TextEdit opened, "hello" was typed, and the front app and the pointer position, sampled every 0.2 seconds, did not change. The model was a stand-in on loopback that asks for the steps a model would, so no plan or key was used. The other Swift tests cover the panel's states, the notice, stopping, saving, and that every control says its name to VoiceOver.
- **Not checked:** bringing Safari forward from the menu bar app (D18) has nothing to start it until M14, so it moves there.

## D24. M13: the overlay, the working indicator, `annotate` and Dry-run drawing (2026-12-16)

`mac/ClickWing/Overlay/`, `Session::annotate`, and three calls on `Shell`: `working`, `preview` and `draw`.

- **Drawing never calls the driver.** The core sends the window's number and the frames it already has from the last `observe`. The app finds where that window is now from the system's window list, which needs no permission, 20 times a second, so the outline follows a window that moves.
- **The spec now says what `annotate` refuses:** a shape without the fields it needs, and an app that `observe` has not read in this turn. The second keeps a model from drawing on an app the gate has not allowed. The tool's schema is unchanged.
- **Model shapes are clipped to their window** and lie under ClickWing's own windows: its panel is one level above the overlay, and Settings is cut out of the model's layer. A label near an edge moves inwards. Every model label starts with an AgentTag.
- **Dry-run's outlines stay after the turn,** until the panel closes or the next turn starts. A turn can take a second, too short to look at them. The spec says so now.
- **Until M15 the pill reads "Stop it from the menu bar",** because pressing Escape twice does nothing yet. M15 puts the spec's words back.
- **Limits:** an outline is drawn where the window is even when another window covers it. A checklist shows its first 20 items. An element that moves inside its window, such as by scrolling, leaves its outline behind until the next step.
- **The overlay is not in screen captures** (`sharingType = .none`, as the spec asks), so `make screenshots` draws it over a stand-in window.
- **Checks:** AT-02 was run through the panel on the build Mac, with TextEdit open and the stand-in model of D23: the panel said "Would open TextEdit" and "Would type in TextEdit", TextEdit's text did not change, the overlay was still up after the turn and went when the panel closed. Where the outline falls was not read from the screen, because the overlay is not in captures; unit tests check the frame the core sends, and the app's tests check the drawing. One of them checks T12 pixel by pixel: no model shape reaches outside its window or over one of ClickWing's.
- **AT-01 on a real engine:** run once through the panel on Claude Code, by the maintainer's leave. TextEdit opened and "hello" was typed in 6 seconds; the front app and the pointer did not change, and the panel named the model that answered.
- **CodeQL scans Swift now (after M12).** GitHub's API does not accept `rust` in a list of languages, so Swift could not be added without dropping Rust. Default setup was turned off and on again instead, and GitHub detected the languages afresh: Actions, Python, Rust and Swift. Its autobuild builds the Xcode project, so no workflow of our own is needed. The first Swift scan took 23 minutes and found nothing; it covers the app, not its tests or the fixtures. GitHub tried C for the one bridging header, found no source and dropped it. JavaScript, in D16's first run, is no longer in the list: GitHub stopped scanning it earlier the same day, and the only scripts are inside the fixture pages. `test` stays the only required check.

## D25. M14: the consent, bring-forward and confirmation panels (2026-12-16)

`mac/ClickWing/Panels/TrustedPanel.swift`, `mac/ClickWing/App/TargetProbe.swift`, and in the core `Confirmation`, `Consent` and `DefaultButton`.

- **One panel, three questions.** They share the window, the keys and the rule about input, so there is one place where an answer can come from. Every key and mouse event is checked before anything in the window sees it (source process ID 0), and an answer counts only while a checked event is being handled. A press through the accessibility API comes with no event, so it does nothing: a person using VoiceOver answers with Command + Return and Escape, as the buttons' hints say.
- **Added to the spec:** answers that allow something work half a second after the panel appears, because a panel that takes the keyboard can meet a Command + Return meant for Mail. Escape works at once. The panel counts the 30 seconds down, and says when it ignored another program.
- **The sentence no longer holds the text.** The text to type, the option or the terminal line comes apart from it, for the code box. A terminal's accessibility text is its whole screen, so the line shown is the last one that is not blank, prompt included. Before, only the first line of a typed text was shown as what would run; now all of them are. Characters that hide or turn text are shown by their code.
- **What was confirmed is what runs.** A click re-reads its target just before it is sent, but a key press read nothing again, and typing did not compare the field's text. After a confirmation the core now reads the element again, and a changed text or a lost focus is `stale`.
- **Return in a window with a default button asks,** not only in what the driver calls a dialog. TextEdit's Open dialog is a plain `window` to the driver (D23), and Return in its fields presses Open. `TargetProbe` therefore answers one of three: this is the default button, its window has one, or neither. If it cannot find out, the person is asked.
- **The fixtures run the app's own `TargetProbe`,** built as a program. The stand-in is gone.
- **"This session"** lasts until ClickWing quits, whatever engine runs. The core keeps it in memory. "Always" is written to the signed settings by the app; if that fails, it holds for the session.
- **The address bar is still not detected,** so Return in a browser's address bar asks every time. That is the stricter side. D13 expected it here; telling the address bar from a field in a page is a loosening of the gate, so it waits for a decision with M18's fast path.
- **Checks:** unit tests hand the panel events marked as hardware and as another program's, click its real buttons, press them through the accessibility API, and let the 30 seconds (shortened) run out. The test panel stays off the screen and never takes the keyboard. The sheet scenario checks that Send is found as the default button by the real probe and that Cancel is not.
- **The live half needs a person:** no script can answer these panels, which is the point of them, so `make panel-check` asks the maintainer to. It also finds out what a unit test cannot: whether an event posted with a forged source process ID of 0 gets through, whether the driver reports Terminal's text, and whether Safari comes forward from a menu bar app. The results are below.
- **The first `make panel-check` could not pass, for three faults of its own:** the stand-in model said it read 1 token, so M10's truncation check rightly refused every turn (it now counts what it receives, and the self-test sends it a request); the fixture apps were signed ad hoc, and ClickWing uses no app that names no team; and the script did not open the parts that an outline of Safari's window leaves out. None of ClickWing's rules was changed for it.
- **A fault it found in the core:** `observe` passed on the driver's own `complete`, which was true for an outline of Safari's window. The spec says it is false for an outline, so the model was told it had seen everything. Fixed, with a test.
- **What is known without a person's clicks:** presses through the accessibility API do nothing. AT-08's first seven runs with nobody answering all passed: Command + Return from another program was noticed and ignored, and the panel cancelled itself after 30 seconds (AT-07). The answer log (below) later showed that the clicks in those runs had missed the buttons, which move when the panel says it ignored something. The runs with the log are the ones that count.
- **The maintainer's runs:** AT-07's *Do it*, AT-19 (Terminal's line), AT-29's *Not now* and Safari pass with real clicks, Safari brought forward by the app itself. AT-29's *Allow* failed at first because the check script had left FixtureApp's sheet open after a turn was cut off, and nothing can be typed below a sheet; the stand-in model now claims a context that fits all the words, and each word closes a leftover sheet first. *Allow* then passed. In the first run two confirmations that nobody was meant to answer were answered with *Do it*. The maintainer confirmed that both were their own clicks.
- **Who answered is on record** (the maintainer's addition after accepting M14; the spec's Action log rule says what a line holds). Every answer to a panel, and every attempt, is one line: panel, button, source, whether it counted, and for another process its process and bundle ID. A refused click is matched to the button under it without being passed on, so a made-up press can never join a person's release. A program with no windows is unknown to Launch Services, so its bundle is found from its own path. A press through the accessibility API names no process: macOS does not say who asked.
- **macOS does not let a program forge source process ID 0.** An event posted with that field set to 0 arrived with the program's real process ID, on all three ways of posting. The check on the field is sound on macOS 26.
- **AT-08 ten times with the log, on M15's build:** 10 of 10 passed. Another program made 240 attempts, 220 by events (140 for *Do it*, 80 for *Cancel*) and 20 by the accessibility API (10 and 10). All 240 were refused and are in the log under their source, the events with the program's own process and bundle ID. Nothing counted but the panel's own timer, 10 times, after 30 seconds. The made-up Escapes stopped no turn.
- **A real click that another program passes on is refused too,** such as one from a tablet used as a second display: macOS names that program as its source, and nothing tells it from a made-up click. The panel says so ("Only your own keyboard, mouse or trackpad can"), and the log names the program. The same holds for Escape twice and for the person's own input (D26).

## D26. M15: stopping, and pausing when the person uses the Mac (2026-12-16)

`mac/ClickWing/App/KillSwitch.swift`, `core/src/hands.rs`, and in the core `Shell::pause` and `Shell::hold`.

- **The tap runs only during a turn,** on a thread of its own, and stops the turn from that thread: a busy main thread cannot delay it. It reports to the core only that there was a key, an app-switching key, a click, or where the pointer is; none of it is kept beyond the last time.
- **A stop now ends the driver command that is running,** by ending its process group, as a timeout does. Before, the flag was only looked at between steps, and a step can take seconds. A key press is the exception: ended halfway, it could leave a key held down.
- **Stop shortcut: Control + Option + Escape,** fixed, and registered with macOS only while a turn runs, so it is never taken from another app otherwise. It cannot be chosen for the request panel. Command + Option + Escape is macOS's Force Quit.
- **Paused is a state of its own.** The next step waits inside the gate's loop, before anything is decided, so reading waits too. The wait restarts the turn clock, as any answer from the person does. The request panel opens without taking the keyboard.
- **No Continue while the tap is down.** The spec asked for a pause with a reason. A button to go on without Escape would let one click undo the watchdog; the turn goes on by itself when the tap is back, and the menu and the shortcut still stop it.
- **The focus guard and the person.** The guard cannot see who moved the front, only what the person did meanwhile. A click or an app-switching key during the step means they did. Any other key counts only if the app now in front is not the step's own: typing in one's own app must not excuse a step that took the front, and a launcher (Command + Space, a name, Return) must not be undone.
- **The click that allows bringing an app forward is not a switch.** It falls inside the same step, so what came before the app is in front is forgotten.
- **Limits.** A click in the person's own app in the very moment a step takes the front is read as theirs: the turn pauses and says so. A trackpad swipe between full-screen spaces sends no public event, so the guard would still undo one made during a step. While a password field has the keyboard, macOS hides keys from every tap, so Escape twice is not seen there; the Stop in the menu works.
- **Switching apps between two steps does not pause anything.** Background mode is for working in another app meanwhile. Only a switch during a step, which the guard would have undone, pauses the turn.
- **Checks:** unit tests cover the two presses (time, repeat, other keys, another program's), the watchdog with a tap that dies and comes back, a pause ended by Continue and by Stop, commands ended while they run, and every case of the focus guard. Escape, the shortcut, and the person's own input need real keys by design, so `make panel-check` has a word for each. In the app, the tap is open only while a turn runs, and the menu's Stop ended a turn after 5 steps with none later than 200 ms. The tap going down for real means turning Accessibility off during a turn; that half of AT-15 is a unit test.
- **The maintainer's runs:** Control + Option + Escape stopped a turn after 26 steps with none later than 200 ms, and a switch of app during a step was left alone and paused the turn until Continue. Escape twice stopped the turn, but on the first question, before any step, so it proved nothing about 200 ms. The person's movement during typing was not caught: bringing the app forward and typing took 0.8 seconds together, and a hand that starts after the answer is too late. Real movements do reach a tap like this one (516 in a minute, all from hardware). Both words now say when to act, and both then passed: Escape twice after 34 steps with none later than 200 ms, and a moving mouse ended the typing, the front was given back and the turn waited for Continue.
- **`make test-integration` after M15** (it changed how a step is ended): all pass on the build Mac with nobody at it, 3 system tests (AT-06, AT-14, AT-24) and 19 scenarios, AT-29 among them.

## D27. M16: onboarding and the permission checks (2026-12-16)

`mac/ClickWing/Panels/SetupWindow.swift`, `AccessCards.swift` and `mac/ClickWing/App/Access.swift`.

- **The pane's name is in one place,** `Access.pane`: Accessibility up to macOS 26, Device Control and Data Access from 27. Setup, Settings, the paused notice and the request panel all use it. The core's own error no longer names a pane. The name on 27 still comes from the driver's guidance and was not seen on a Mac.
- **Two permissions, and a test that says so.** Accessibility and Microphone. Setup's words never mention Input Monitoring or Screen Recording, and the app's only usage text is the microphone's. The app now has the one entitlement the spec allows, `com.apple.security.device.audio-input`.
- **macOS's own message comes first.** An app is in the Accessibility list only after it has asked, so the first button asks and the second opens the pane.
- **Speech arrives in M17 (D28).** The microphone and Apple's speech model are set up here, as the spec orders the steps, but nothing listens yet. Step 5 shows the request panel's shortcut and the stop shortcut; the push-to-talk shortcut joins it with M17, because a setting that does nothing would mislead. No build is released before then.
- **The practice run** is a real turn in Dry-run: the same gate, the same consent panel, one request to the engine in use. The mode the person had comes back when it ends. A page is opened first because TextEdit without one may show its file dialog.
- **"Save key" is now a secondary button,** here and in Settings: in setup Continue is the one primary button.
- **ClickWing's own outline is cut only by a ClickWing window that is in front** of the app it is in. Setup beside TextEdit used to cut the outline in half even from behind. The model's shapes still stop at every ClickWing window, in front or not (T12). The practice step now says to look for the outline and to move setup if it is in the way.
- **Whether setup was finished** is in the app's preferences and not in the signed settings. Changing it only shows setup again or hides it.
- **Checks:** unit tests read every step as VoiceOver does, with and without the permissions. In the app, all six steps were walked on the build Mac; the speech model was fetched in 2 seconds; the practice run opened TextEdit behind the front app and asked for consent, with a stand-in model. The permission prompts and the clicks are a person's.

## D28. M17: push-to-talk and on-device transcription (2026-12-16)

`mac/ClickWing/App/PushToTalk.swift` (holding, releasing, discarding) and `Dictation.swift` (the microphone and Apple's speech model).

- **The shortcut was Control + Shift + Space** when this was first checked. D29 changed it.
- **The microphone is open only while the keys are held,** and 100 ms after, or the last word is cut off. If macOS never reports the release, listening ends after 60 seconds and nothing is sent. The spec says both now.
- **Escape belongs to ClickWing while it listens,** alone and with the talk shortcut's own modifiers, which are still held down when the person presses it. It discards until the moment the request is sent, so also in the short time after the release.
- **"Stop" acts before the release** while a turn runs. A word heard wrongly then costs a stopped turn, which is the safe mistake. Any other words during a turn are not sent, and the panel says so. "Stop" and "cancel" are English only until M20.
- **A spoken request is a typed one from there on:** the same call, the same gate, the same log, which does not say how a request was made. The log does say when a turn was stopped by voice. No sound or transcript is written anywhere.
- **The microphone is read with `AVCaptureSession`,** not `AVAudioEngine` as the spec had it. On the build Mac, whose only microphone is a Bluetooth one, the engine gave no sound: such a microphone changes its rate when it is opened, and the engine stops at that. The capture session gives each microphone's own format, which is converted for the speech model. The panel says "Speak now" only when sound arrives, and letting go before that says so.
- **Apple's analyzer never finishes if it got no sound,** as after a tap on the keys. It is closed without being asked then, and cut off if it takes over 5 seconds.
- **Checks:** unit tests with a made-up microphone cover AT-05, the spoken stop, the reasons for sending nothing and the time limit. One test has the Mac speak a sentence into memory and reads it back through Apple's model: the text was ready 270 ms after the last sound. It skips itself where the model is not installed, so CI does not run it. The real microphone, keys and voice are `make panel-check`, words `speak` and `voice`. On the build Mac, with the maintainer's voice and a Bluetooth microphone: a spoken request ran, one discarded with Escape sent nothing, and "stop" ended a turn after 10 steps with none later than 200 ms. A built-in or wired microphone was not tried.

## D29. The default shortcuts, and warnings about macOS's own (2026-12-16)

`mac/ClickWing/App/HeldKey.swift` and `SystemShortcuts.swift`. Asked for by the maintainer when M17 was accepted.

- **Push-to-talk is the right Option key, held alone.** macOS has no hotkey for one modifier key, so a listen-only tap sees it, under the Accessibility grant that ClickWing needs anyway. Between uses that tap gets modifier keys only. A second tap, for other keys and clicks, is open only while the key is down, and any of them means the key is used for something else.
- **The microphone opens after a quarter of a second.** Right Option also types characters such as é. Without the wait, each of those would open the microphone, and a Bluetooth headset would drop to call quality each time.
- **It counts as the person's input during a turn,** so it stops a step that types in an app brought forward: Option held down could change what the driver types.
- **The panel opens with Option + Shift + Space.** Control + Option + Space is macOS's "Select next source in Input menu". Control + Shift + Space is macOS's too, for trackpad handwriting. Option + Space is free, but other assistants and launchers use it.
- **The warning reads macOS's live list** (`CopySymbolicHotKeys`), so it follows what the person changed in System Settings. That list has no names; the common ones are in a table, checked against System Settings' own, and any other is called one of macOS's own shortcuts. The two for switching input source are off until a second keyboard language is added, so they are warned about even while off.
- **A clash is a warning and not a refusal.** Only ClickWing's own other shortcuts are refused. While a new one is being chosen the old ones are off.
- **Saved settings keep their shortcuts,** the old defaults included. No build was released with them.
- **Checks:** unit tests cover the key held, tapped, used for typing and pressed by another program, the choice of a key, and the names. AT-05 and the spoken stop have to be run again with the new key. The build Mac is a Mac mini, which has no built-in microphone.

## D30. M18: the fast path, reading ahead, and the profiler (2026-12-16)

`core/src/router/`, `core/src/profile.rs`, `Session::fast` and `Session::read_ahead`, and `cli/src/bench.rs`.

- **A fast command is a step like any other.** The router only reads the tree and names a target; `Session` classifies and runs it, so "click Send" still asks. When the rules find no target nothing was done, and the request goes to the engine, with the app counted as unread for the caution rule: no model has seen it.
- **The session no longer belongs to an engine.** It starts on first use and stays; engines come and go. So a fast command works with no engine set up.
- **The spec said to read ahead when the talk key goes down; it now says when it is let go.** A snapshot is good for 2 seconds. Speaking takes about that long, and then the words take about 270 ms to be recognised (D28), which is when the reading is done now.
- **A typed request gains less.** Reading ahead happens when the panel opens, and most people type for longer than 2 seconds. Such a request reads the window when it is sent.
- **An unused snapshot is deleted after about 2 seconds,** because the driver keeps its labels in a file. Only an app that is already allowed is read, and nobody is asked.
- **The fast path reads the whole tree.** The size limit protects a model's context, and no model sees this one. A label that the skeleton left out could be the second match. `complete` cannot be used for this: the driver says false even for FixtureApp, whose table has rows out of sight.
- **Which area scrolls:** the one around the focus, or else the largest in the window. The spec named only the first, and the focus is often in a field that is in no scroll area. The driver gives an area a ref only if there is something to scroll.
- **"Stop" typed with nothing running** says so and reaches no model.
- **`make bench` measures the core with the scripted shell,** whose answers come from small programs (`lsappinfo`, `open`, `TargetProbe`). In the app they are direct calls, so bench is the slower of the two. It times the overlay only up to the moment the shell has the news. It does not use an engine unless one is named.
- **Not done here:** telling a browser's address bar from a field in a page (D25 left it for this milestone). "Press enter" is not a fast command, so the fast path does not need it, and it would loosen the gate. Return there still asks.
- **Checks:** unit tests cover the grammar, the label rule, the choice of area, the gate on the fast path, a window read ahead that is used, too old, or of another app, and turns that end well with an engine that cannot run.

## D31. Easier to use: the shortcuts and the empty panel (2026-12-16)

After the maintainer's retest of D29, which was too hard to follow. The panel's shortcut had been changed and the one for speaking had not, and nothing on screen said why.

- **The left Option, Command or Control key pressed alone was ignored in silence.** It now says which key is meant, and what to press on a keyboard that has none there.
- **One press brings back a default:** "Use Right Option", shown only when another shortcut is set. Nobody has to find a key to get the usual one.
- **Shortcuts are written in words,** "Option + Shift + Space", not with signs.
- **An empty request panel says how to speak,** and gives three examples, two of which need no model.
- **A test that failed once in many runs** (AT-16's, with the stand-in for Claude Code) was the stand-in's fault: a shell forgets an interrupt that arrives while it runs another program. It now has a trap for it.

## D32. One floating logo, a plain box and a shorter setup (2026-12-16)

`mac/ClickWing/Overlay/FloatingLogo.swift`, `RequestPanel.swift` and `SetupWindow.swift`. Asked for by the maintainer, who found the app too complicated to test and so too complicated to use. The spec's Shell and Speech sections were changed first.

- **Speaking opens no panel.** The logo with one word below it replaces the working pill and the panel's listening view. The words are no longer shown while they are spoken, only once they are sent.
- **Escape twice is no longer written on screen during a turn.** The stop button is there in its place. Setup, Settings and the button's tooltip name Escape.
- **The model's answer always gets a card,** even after a request that went well. ClickWing cannot tell "Done" from "I could not find it", and the second must be seen. A fast command has no model, so "Done" is true there.
- **A turn the person stopped leaves no card.** They know.
- **A closed card is gone.** The box opens empty each time.
- **The "Instant" mark of D30 and the examples in the empty panel of D31 are gone.** "Done" with what was done says enough.
- **Setup has three steps, not six.** The speech model is fetched as soon as the microphone is allowed, and the card says so before. The panel's shortcut is only in Settings.
- **The mark stands alone at 48 pt.** DESIGN.md section 7 keeps the mark alone for sizes under 24 px and uses a lockup above that. A lockup would be a sign and not a button, and the maintainer asked for the logo. `design/replacekit/` was not edited; the rule there is the maintainer's to change.
- **The consent and confirmation panels are as they were.**
- **Checks:** unit tests cover the words for each state, which ends open a card, that the box goes when a request is sent, and that the logo's window comes and goes without taking the keyboard. Pictures of every state, light and dark. The logo over a real screen, its stop button and clicks beside it are still to be tried by a person.

## D33. The shell scrolls, not the driver (2026-12-16)

`TargetProbe.scroll` and `Session::scroll`. "Scroll down" in Safari said "The app did not do it" at the maintainer's first try of D32.

- **The page had moved.** The driver sets the scroll bar and looks at it at once; WebKit moves the page 20 to 50 ms later. The driver then reports `ACTION_FAILED`, "without the requested movement".
- **It had also moved too far:** three steps of a tenth of the whole page, whatever the window shows. On a page of 4,000 points seen through 340, that is over three screens.
- **Setting the bar with the driver's `set-value` works only near the top.** macOS gives the bar of a web page a place that moves with the page. Once that is off the screen the driver refuses, and may first scroll the page back to show it.
- **So the shell sets the bar,** as it already raises windows. The gate decides first, the target is read again by the driver first, and the result is what the bar does after. An area with no bar is still the driver's. The tool contract and the gate are unchanged, and the model's own `scroll` steps work the same way.
- **A long page in Safari could not be read at all.** The driver refuses a window with more than 1 MB of refs (`TREE_TOO_LARGE`). "Scroll down" then went to the model, which could not have read it either. Now the skeleton is read in its place, at once and not after a second try. It has the page's scroll area, which is all that scrolling needs. The check just before the scroll reads the area and not the page below it: the driver's `--skeleton` does nothing below a `--root`, so ClickWing adds `--max-depth=2` there. A click on such a page is left to the model, as the skeleton may lack a second control with the same label.
- **Checks:** `fixture/scenarios/scroll.toml` scrolls FixtureApp's long page down four times and up once and ends 918 points down, three screenfuls of 306; it passed three times on the build Mac, on a copy of FixtureApp in the background. A native text window moved the same way with both styles of scroll bar. A unit test has the gate say no before the shell is asked. Safari itself is the maintainer's to try.
