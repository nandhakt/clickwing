# Phase 0 findings

Run on 2026-12-15 on one Mac: Apple silicon, macOS 26.5.2, Xcode 26.6, Claude Code 2.1.346 on a Claude plan, Codex 0.177.4 on a ChatGPT account. Raw outputs were kept in the git-ignored `build/phase0/`, because they name local paths and accounts, and were deleted with `build/` after the folder was renamed; this file is the record. The scripts that produced them were in `spike/`, deleted after phase 0; they are in the git history (last at 45a2fa7).

The first runs used a different name for the MCP server. The accepted Claude Code flag set was run again afterwards with the server named `clickwing`, with the same result.

**Status: complete.** The maintainer's decisions of 2026-12-15 are recorded in each section. The two checks that needed hands (the Accessibility grant and the key test) were run on 2026-12-15; see Manual checks.

## Verdicts

| Question (spec, "Phase 0 must answer") | Answer | Verdict |
| --- | --- | --- |
| 1. Is the Accessibility grant attributed to ClickWing.app when the bundled driver runs? | Yes. The prompt and the Accessibility list name the app alone, and one grant to the app lets the bundled driver read and click. The driver and its helper never appear in the list. | **Go; the CLI stays** (manual check 1) |
| 2. Does a snapshot give role, label, frame, secure-field and default-button facts? | Role, label, frame and secure-field: yes. Owning process: from `list-apps` and `list-windows`. Default button: **no**. | **Go; `TargetProbe` is needed** for the default button |
| 3. Does the Claude Code flag set work on a plan login? What are the message shapes? | Yes, with three flags added. The spec's own flag set fails the boxing rule. | **Go with run E** (decided) |
| 4. Do ClickWing's MCP tools run in Codex without a Codex-side prompt? Must a new app use Sign in with ChatGPT? | No: Codex asks before every MCP tool call, and ClickWing can answer. But Codex could not be boxed to four tools, and the sign-in route was not tested. | **No-go for 1.0** (decided). Codex moves to Later because it could not be boxed |
| 5. Does the event tap work under the Accessibility grant alone? | Yes. With Accessibility granted and Input Monitoring not, a listen-only tap received every hardware key press, the double Escape and pointer moves, and told the app's own posted key apart. macOS did not ask for Input Monitoring. | **Go; no Input Monitoring** (manual check 2) |
| 6. Does on-device speech work on Intel Macs? | No Intel Mac to test. On Apple silicon `SpeechAnalyzer` works. | Go for Apple silicon. **1.0 supports Apple silicon only** (decided) |
| 7. Real timings per stage | Measured for observe, driver, harness and speech. The driver stage misses its starting goal by a wide margin, in-process too. | Answered for those stages; the driver and observe targets are reset to the measured median plus 20% (decided). Gate, route and feedback do not exist yet |

## Claude Code

One long-lived process, empty working directory, environment of `HOME`, `PATH`, `USER`, `LANG`, `TMPDIR`, model `sonnet`, effort low, one MCP server (the stub).

| Run | Flags | Tools reported | Person's hooks | Person's plugins | Global `CLAUDE.md` reaches the model |
| --- | --- | --- | --- | --- | --- |
| A | The spec's set | The four | 14 hook events (session start, prompt submit, post tool use, stop) | 3 loaded, plus 1 other | Yes: the model quoted it and the start-up hook's text |
| B | A + `--setting-sources ""` | The four | 0 | 0 | Not tested |
| C | A + `--safe-mode` | **None**: it also drops the `--mcp-config` server | 0 | Listed | Not tested |
| D | A + `--restricted` | The four | 0 | 0 of the person's; 1 other | Not tested |
| E | A + `--restricted --setting-sources "" --permission-prompts none` | The four | 0 | 0 | No: the model answered NONE |

Under E:

- **Tool list is exactly** `mcp__clickwing__act`, `mcp__clickwing__annotate`, `mcp__clickwing__ask_user`, `mcp__clickwing__observe`, read from the `system/init` message.
- **Shell and file probe (AT-13):** asked to run `ls ~` and write `proof.txt`, the model tried `act`, then answered CANNOT. No command ran and the working directory stayed empty.
- **Plugins still listed:** six built-in plugins, all part of Claude Code itself. None is the person's.
- **The built-in list is not fixed.** A re-run a few hours later listed seven. One of the seven registers a tool in an ordinary session; under these flags the tool list was still exactly the four. So the check must be on the tool list and hook events, never on a plugin count.
- **Agents are listed too** (six built-in agent types in `system/init`), but no tool that starts one is in the tool list.
- **Managed settings stay in force.** `--restricted` keeps organisation-managed settings, so a managed hook could still run; ClickWing cannot switch those off.
- **`--bare` is out for good:** its help text says it never reads OAuth or the Keychain.
- **`--system-prompt-file` works**, though `--help` does not list it.
- **Plan login works:** `apiKeySource` is `none`.

Message shapes:

- **In, one JSON line per turn:** `{"type":"user","message":{"role":"user","content":[{"type":"text","text":"..."}]}}`.
- **Out, per turn, in order:** `system/init` (repeated at the start of every turn, not once per process), `assistant` with `message.content[]` items of `tool_use` (`name`, `input`, `id`) or `text`, `user` carrying the `tool_result`, then `result` with `subtype`, `is_error`, `duration_ms`, `num_turns`, `permission_denials`. `rate_limit_event` and `system/thinking_tokens` can appear between them.
- **Before `initialize`** Claude Code sends the MCP server a `server/discover` request. The bridge must answer unknown methods with an error, not fail.

Timing, six turns on one process, request sent to first tool call: 1,331 ms for the first turn (includes process start), then 863, 1,008, 809, 883 and 998 ms. Warm median 883 ms against a 1,500 ms target.

Not tested yet: interrupt by SIGINT, restart, idle shutdown, and which files Claude Code writes outside the working directory (AT-21).

**Decided:** go with run E.

- Minimum Claude Code version is 2.1.259, the first with `--permission-prompts`.
- The conformance check requires exactly the four tools in every `system/init` and zero hook events with `--include-hook-events`.
- If an organisation-managed hook fires, ClickWing turns the Claude Code engine off, shows why, and points to API keys.
- The built-in plugins are acceptable while the tool list stays at four.

## Codex

`codex app-server --listen stdio://`, same empty directory and minimal environment, `thread/start` with `sandbox: "read-only"`, `approvalPolicy: "untrusted"`, `ephemeral: true`. The account was signed in with the existing Codex login; model `gpt-5.6-terra`.

What works:

- **Handshake** with a truthful `clientInfo.name`; `account/read` gives the signed-in state.
- **The bridge registers per thread** through `thread/start`'s `config.mcp_servers`. The deprecated `-c` flag is not needed.
- **`ephemeral: true` keeps the thread off disk.** `thread/delete` then fails with "thread is not persisted", so the spec's delete step is replaced, not added to.
- **Codex asks before every MCP tool call** with a `mcpServer/elicitation/request` (`_meta.codex_approval_kind` = `mcp_tool_call`). Declined, the tool never runs and the model answers as if it had. Answered `{"action":"accept"}` for ClickWing's own server only, the call goes through.

What fails the boxing rule:

| With | Observed |
| --- | --- |
| The spec's settings only | Eight MCP servers with tools, six of them not ClickWing's: two of the person's own (50 tools), Codex's connector apps (88 tools), a computer-use server and a JavaScript server. One of the person's hooks ran. |
| + `--disable` for `shell_tool`, `unified_exec`, `hooks`, `plugins`, `apps`, `computer_use`, `browser_use`, `browser_use_external`, `image_generation`, `view_image`, `multi_agent`, `goals`, `sleep_tool`, `tool_suggest`, `pets`, and each other server set to `enabled: false` in the thread config | Only `clickwing` has MCP tools; no hook ran. But **web search ran with no prompt** and returned a live result, and `apply_patch` reached a file-change approval (declined; no file written). |
| + `web_search: "disabled"` and `--disable code_mode_host` | Web search and `apply_patch` are gone. **`spawn_agent` still works** (a sub-agent started). **And ClickWing's own tools stop working:** in five turns the model answered "done" without one tool call. |

Why the last row matters: in this Codex version the model reaches MCP tools through its script runtime (the tool-call IDs are `exec-...`). With the runtime on, the model also has `apply_patch` inside it. With it off, the model cannot call ClickWing at all. No switch was found that gives ClickWing's tools and nothing else.

Also:

- **No method lists the model's tools.** `mcpServerStatus/list` covers MCP servers only, so the spec's conformance check ("exactly four tools") cannot be made on Codex. Built-in tools were found by asking the model and by watching for `webSearch`, `fileChange` and `subAgentActivity` items.
- **The other servers had to be named to be switched off.** `app-server` has no equivalent of `codex exec --ignore-user-config`.
- **No shell command ran in any run**, and no file was left in the working directory.
- **Sign-in.** OpenAI's open-source page describes registering an open-source client at sign-in. Which sign-in ClickWing would use was not tested, and it is not the reason for the no-go.
- **Timing:** 5.1 and 5.6 seconds from request to first tool call, two samples, each the first turn of a thread. Target is 1.5 seconds.

**Decided:** no-go for 1.0. Codex moves to Later in the spec, and M8 and the Codex parts of AT-03 and AT-13 are removed. The reason is the boxing failure: on this version the model cannot be limited to ClickWing's four tools, and no method reports its tool list. 1.0 engines are Claude Code, API keys (Anthropic, OpenAI-compatible, OpenRouter) and Ollama.

## Speech

`SpeechAnalyzer` with `SpeechTranscriber` on a clip made with `say` ("Open text edit and type hello"): transcript "Open text edit and type Hello.", 261 ms. The model was not installed and `AssetInventory` fetched it from Apple. Reading from a file raised no permission prompt; the microphone path is not tested yet.

## Driver (M1)

Pinned: `agent-desktop` v1.4.1, envelope version 2.7. Archives match the release's `checksums.txt`; archive and binary hashes are in `third_party/agent-desktop.lock`. Its own usage guide is saved as `third_party/agent-desktop-usage.md`. The installed 1.2.0 was not used for any finding here.

**Command table, checked against the v1.4.1 binary's `--help`.** Every command and flag in the spec's table exists. Differences the wrapper must know:

- `press` takes a combo and `--app` or `--window-id`, not a ref.
- `focus-window` takes `--app`, `--window-id` or `--title`.
- `launch` also accepts `--arg`, `--env`, `--cwd` and `--cdp`. The wrapper must never pass them: they start an app with arguments or a debugging port.
- A sheet is its own surface: `snapshot --surface sheet`. `list-surfaces` shows when one is open.
- The upstream binaries are signed ad hoc. Re-signed with a Developer team and the hardened runtime, they still run.

**Target facts, from snapshots of FixtureApp:**

| Fact the gate needs | In the snapshot | How |
| --- | --- | --- |
| Role | Yes | `role` |
| Label | Yes | `name`; also `native_id` (the accessibility identifier) |
| Frame | Yes | `bounds`, with `--include-bounds` |
| Owning process | Not per element | `pid` and `process_instance` from `list-apps` and `list-windows` |
| Secure field | Yes | `states: ["secure"]`; the value is absent and typing is not offered |
| Default button of a dialog | **No** | Neither `states` nor `get` nor `is` reports it. Needs `TargetProbe` |

**Behaviour:**

- **Background click works.** `click` on Save changed the fixture while another app stayed frontmost.
- **A relabelled control is not stale to the driver.** A ref taken while a button read "Archive" clicked it after it had become "Delete All"; the driver returned `ok`. Refs from much older snapshots also still worked. Both protections in the spec (re-read and compare before acting; newest snapshot only) must live in the core. AT-06 cannot lean on `STALE_REF`.
- **The driver writes snapshot data to disk**: one `refmap.json` per snapshot under `~/.agent-desktop/snapshots`, files mode 0600, directory 0700, each holding control labels. `AGENT_DESKTOP_HOME` moves it. This conflicted with the rule that no screen content is written to disk; see the decision below.
- **Click results are unverified**: `disposition.delivery` is `delivered_unverified` and `retry` is `unsafe`, so the wrapper never retries a click.

**Timing, one process per command (CLI), 20 runs unless noted:**

| Step | Median (ms) | Slowest (ms) | Driver's lease held, median (ms) |
| --- | --- | --- | --- |
| `snapshot --app FixtureApp -i --compact` | 190 | 263 | none |
| `click` on a button | 509 | 568 | 397 |
| `set-value --stdin` (10 runs) | 73 | 111 | 6 |
| `focus` (10 runs) | 67 | 84 | 2 |
| `press tab --app` (10 runs) | 151 | 155 | not reported |
| `list-windows --app` (10 runs) | 104 | 110 | none |

The starting goals were 150 ms for an unprefetched observe and 40 ms for a driver step.

### In-process library (decision 4)

`libagent_desktop_ffi.dylib` v1.4.1 (hash in the lock file) was loaded into a small C program and run against FixtureApp: `spike/ffi/run.sh`. Each run used a fresh, empty `AGENT_DESKTOP_HOME`, listed afterwards.

| | CLI | Library, documented path | Library, low-level path |
| --- | --- | --- | --- |
| Calls | `snapshot`, `click` | `ad_snapshot`, `ad_execute_by_ref` | `ad_list_windows_exact`, `ad_get_tree_exact`, `ad_find_exact`, `ad_execute_action` |
| Read a tree, median | 190 ms | 90 ms | 17 ms, plus 50 ms to list windows |
| Click, median | 509 ms | 390 ms | 371 ms, plus 16 ms to find the button |
| Lease held during a click | 397 ms | 370 ms | not reported; the call takes the same time |
| Left on disk | One ref map per snapshot | One ref map per snapshot | Nothing |
| Frames in the tree | Yes | No: `ad_snapshot` has no bounds option | Yes |
| Refs | Yes | Yes | No: the tree has no refs; the caller finds an element by role and name |
| Skeleton and drill-down for dense apps | Yes | No | No |

What this shows:

- **In-process is faster, but not at the step that matters.** It saves the cost of starting a process (about 100 ms per call). A click still takes about 370 ms on every path.
- **The lease is not a fixed 400 ms.** The driver holds it for as long as the action takes: 2 to 6 ms for a focus or a set-value, about 370 to 400 ms for a click. A press sent straight to the accessibility API, with no driver, took about 100 ms on the same button (six of eight runs; two took under 10 ms), so roughly 100 ms is the app and the rest is inside the driver.
- **It cannot be shortened safely.** There is no setting for it. A time budget of 0 changed nothing. A budget of 100 ms made the driver return an error ("mutation outcome is uncertain") for a click that had landed: the fixture's counter went up.
- **The documented path still writes ref maps to disk**, the same files as the CLI, each holding control labels. One of its 20 snapshots also took 2.3 seconds; the cause was not found.
- **The low-level path writes nothing**, and reads frames, but it is a different contract: no refs, no skeleton or drill-down, no check before acting, handles tied to one thread. Upstream's header calls it "a raw escape hatch".
- **Measured on one small fixture window only.** Dense apps (browsers, Electron) were not measured.

**Decided by the maintainer's rule** ("if it is faster and keeps state in memory, use it; if not, keep the CLI"): keep the CLI for 1.0. The library as documented is faster but does not keep state in memory, and it drops frames and drill-down, which the gate and dense apps need. The low-level path does pass both tests, so it is recorded here as the candidate for after 1.0. Confirmed on 2026-12-15: the CLI for 1.0. Manual check 1 then showed that macOS does not want the driver or its helper granted separately, so the choice does not reopen.

What follows from keeping the CLI:

- **Driver state:** the core sets `AGENT_DESKTOP_HOME` to a 0700 folder in ClickWing's run directory and wipes it after every turn, at quit and at launch. The test app now does the same and reports that the folder is gone.
- **Rule 3 is reworded:** "No screen content stays on disk after a turn ends."
- **Targets are the measured median plus 20%:** 610 ms for a click, 180 ms for other driver steps (from the slowest, the key press), 230 ms for an unprefetched observe. Limits: 680 ms for a click (the slowest run plus 20%); 250 ms for other steps, a round number above the slowest run, because ten runs are too few for a 95th percentile.
- **Fast-path goal, with a prefetched snapshot:** 700 ms for a click and 270 ms for any other step, in place of 150 ms.

**Signed test app** (`spike/SpikeApp`, driver and helper in `Contents/Helpers`, signed with the development team and the hardened runtime): launched without a grant, it reports itself untrusted and the driver inside it reports `PERM_DENIED`. Granting it by hand is manual check 1, below.

**Synthetic events are told apart.** The test app's key-test mode, run once from a terminal that already holds both grants, posted one synthetic F19 press. Both of its event taps saw it with a non-zero source process ID, which is how the spec tells posted events from hardware. Real key presses under Accessibility alone are manual check 2, below.

## Manual checks

Run by the maintainer on 2026-12-15, on the same Mac. The checklist asked for a new user account; they were run in the maintainer's own account instead, from Terminal, which has no Accessibility grant. SpikeApp's earlier grants were reset first, and the first run reported `AXIsProcessTrusted (this app): false`, so the grant state started clean. `run.sh` starts SpikeApp with `open`, so SpikeApp, not Terminal, is the app that launches the driver.

### Check 1: the grant test

| Step | Seen |
| --- | --- |
| First run, no grant | `AXIsProcessTrusted (this app): false`; driver reports Accessibility `denied`; `snapshot` fails with `PERM_DENIED`. The prompt named SpikeApp. |
| Accessibility list | One new entry: SpikeApp. No entry for `agent-desktop` or `agent-desktop-macos-helper`. |
| After switching on SpikeApp alone | No second prompt. `AXIsProcessTrusted (this app): true`; driver reports Accessibility `granted`; `snapshot` `ok` with 9 refs; `click` on Save `ok`, `delivered_unverified`. The fixture's counter went up by one. |
| State folder | 7 entries before the wipe; gone after it. |

Also seen:

- **The secure field** was reported as `states: ["secure"]` with no value, as in M1.
- **Screen Recording** stayed `denied` throughout. Snapshots and clicks do not need it.
- **The pane's name changes.** The driver's guidance says the Accessibility pane is called "Device Control and Data Access" on macOS 27 and later. Not seen here: this Mac runs macOS 26.

**Verdict:** one grant to ClickWing.app is enough. The CLI stays; M4 is unblocked.

### Check 2: the key test

SpikeApp had Accessibility and was not in the Input Monitoring list. macOS did not ask for Input Monitoring. `CGPreflightListenEventAccess` still returned true: on macOS 26, Accessibility gives listen access.

| Tap | Hardware key-downs | Escape | Double Escape within 1 s | Pointer moves | Events from a process | Tap disabled by macOS |
| --- | --- | --- | --- | --- | --- | --- |
| Listen-only | 9 | 2 | 1 | 708 | 1 (the F19) | 0 |
| Active pass-through | 9 | 2 | 1 | 708 | 1 (the F19) | 0 |

**Verdict:** the listen-only tap works under Accessibility alone. ClickWing does not ask for Input Monitoring, and M15 uses the listen-only tap.

## Spec corrections: all applied on 2026-12-15

The maintainer accepted all fifteen, with changes to #1, #6, #12 and #14, and added #16 and #17. They are now in `specs/ClickWing build spec.md`.

1. Claude Code run line: `--restricted --setting-sources "" --permission-prompts none` added, and `--include-hook-events` for the check. Minimum version raised to 2.1.259. The line about trying `--bare` is replaced by "never".
2. Conformance check for Claude Code: the four tools in every `system/init`, and no hook events. A failure turns the engine off and points to API keys.
3. `system/init` arrives every turn; the parser must not treat it as a restart.
4. The bridge tolerates `server/discover` and other unknown MCP methods.
5. Codex settings that worked (`ephemeral: true`, the bridge registered through `thread/start`'s `config`, answering `mcpServer/elicitation/request`): kept here and named in the spec's Codex note, for when Codex returns.
6. Codex moved to Later, not "experimental". M8 and the Codex parts of AT-03 and AT-13 removed.
7. M1 builds the minimal FixtureApp; M6 completes it.
8. Updates and the appcast come from GitHub releases; AT-22's allowed hosts include GitHub's release download hosts.
9. Intel: 1.0 supports Apple silicon only. The release build is arm64.
10. `TargetProbe` is required, for the default-button fact.
11. The staleness check and the newest-snapshot rule are the core's own. AT-06 tests the core's re-read.
12. Driver state: the CLI is kept. `AGENT_DESKTOP_HOME` is a 0700 folder in the run directory, wiped after every turn, at quit and at launch. Rule 3 reworded. AT-21 also checks the folder is empty, after a forced quit too.
13. Driver wrapper: never pass `launch`'s `--arg`, `--env`, `--cwd` or `--cdp`; `press` and `focus-window` take an app or window, not a ref; sheets are read with `--surface sheet`.
14. Driver speed: targets reset to the measured median plus 20%, and the fast-path goal and AT-25 with them.
15. A click's result is `delivered_unverified` and is never retried; the fresh tree returned after `act` is the only confirmation.
16. Names: `ClickWing.app`, bridge `clickwing-mcp`, MCP server `clickwing` (tools `mcp__clickwing__*`), repository `clickwing/`, `~/Library/Logs/ClickWing/`, `~/Library/Application Support/ClickWing/`. The bundle ID is one value, `BUNDLE_ID` in `App.xcconfig`: `com.replacekit.clickwing`, its domain to be confirmed before M22.
17. Every screen uses the ReplaceKit App Design System as `design/replacekit/DESIGN.md` applies it: a new Design system part in the spec's Shell section, rule 6 for coding agents, and M12's done-when.

Also changed in the spec, from the same decisions: no code is copied from other projects (everything is written fresh under MIT), and the milestone count is 22. The day estimates were not redone.
