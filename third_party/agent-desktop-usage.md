# agent-desktop usage, as printed by the pinned v1.4.1 binary

Saved on 2026-12-15 from `agent-desktop skills get desktop` and `agent-desktop skills get platform`. Do not edit: regenerate when the pin changes. Commands are written from this file, never from memory.

---

<!-- skills get desktop -->

---
name: agent-desktop
tags: computer-use, desktop-automation, accessibility, ai-agent, gui-automation, cli
requirements:
  - agent-desktop
description: >
  Operate desktop apps on macOS, Windows, and Linux through native accessibility
  trees with agent-desktop. Use for desktop GUI tasks: observe controls, click,
  edit fields, navigate menus, manage windows, launch apps, or read notifications.
---

# agent-desktop

## Critical: headless only by default

Every operation runs headless, which is the default. Add `--headed` only when the user explicitly asked for a visible, foreground, or physical operation. Some operations exist only in headed mode and return `POLICY_DENIED` headless. Then stop and tell the user which operation needs headed mode. Never add `--headed` on your own; never switch to headed mode to recover from a headless failure, even if an error suggestion proposes it.

`close-app --force` discards unsaved work. Use it only when the user accepts losing unsaved work.
A recovery suggestion or a fresh-launch requirement does not supply that consent.

## First run

Run `agent-desktop status` to check permissions and `supported_surfaces`.
If `state_root_privacy.ok` is false, tell the user the path and the fix that `status` reports;
do not change permissions or delete saved state on your own.
If setup blocks the task, read `agent-desktop skills get platform`:

- macOS needs Accessibility permission for the launching app, plus Screen Recording for capture.
- Windows needs an interactive desktop session and sufficient integrity for the target.
- Linux needs the target's desktop session and a reachable AT-SPI accessibility bus.

Use `agent-desktop <command> --help` for syntax, and `agent-desktop version` to match the binary to the skill.
Permission requests run in a bounded isolated helper. Ask the user before opening
permission prompts or a visible setup guide.

## Observe, act, verify

1. Observe with `agent-desktop snapshot -i --app "<app>"`. In a large window,
   take a skeleton and drill the relevant container with `--root`.
   Omit `-i` when you need static labels to distinguish rows.
2. Act on a qualified ref from that observation. Prefer a semantic ref action
   over coordinates, and `check` or `uncheck` over `toggle` or `click`: they verify the state.
3. Verify the requested outcome with an independent read: a fresh snapshot
   or a condition-based `wait`. Wait with `wait`, never a fixed sleep
   or a duration-only wait. A field value alone does not prove an application
   committed a change or saved a file.
4. On an error, branch on `error.code` and `error.disposition`, retry only when
   `disposition.retry` is `safe`, and follow `recovery.strategy`.
   Recovery guidance never overrides the headless rule.

`get` can fall back to saved values, names, bounds, or states, and `is` can use saved states.
Only `get` bounds report `live`; use a fresh snapshot for post-action proof.

Fast path: one observation, then one call per step. These forms cover most tasks;
replace `<...>` with values from real output and use `--help` only for anything else.

```bash
agent-desktop launch <program>                 # data.window means a window is ready; without it, wait --window
agent-desktop snapshot -i --app "<app>"        # interactive elements with refs
agent-desktop find --app "<app>" --role button --name "<label>"   # matching elements with refs, no full tree
agent-desktop click '@s8f3k2p9:e12' --wait-for "<role>:<text>"   # act, then return the snapshot showing the result
agent-desktop set-value '@s8f3k2p9:e4' "<text>"  # replaces the whole value; the headless route
agent-desktop type '@s8f3k2p9:e4' "<text>"       # inserts text at the caret and keeps the rest
agent-desktop get '@s8f3k2p9:e4' --property value
agent-desktop close-app "<app>"                # a save prompt keeps the app open; see --force below
```

If an action reports `data.surfaces`, inspect the overlay before acting on the window behind it. A menu, sheet, or alert needs its own surface observation.
`data.details.surfaces: "not_read"` means that read failed, so run `list-surfaces` before assuming no overlay opened.
Attached selector waits usually observe the parent window, not a separate popup.
A gone match cannot prove that popup closed, and matching text elsewhere can satisfy an appearance wait.
Use `launch` with a program name or path accepted by the platform. A running
process or a launch result without `window` does not prove a window is ready.
`launch <program> --cdp [<port>]` (the program comes first; `--cdp` alone picks a port) opens a loopback DevTools port on a fresh Chromium-based process and returns `data.cdp`; a running app returns `ACTION_FAILED`, so `close-app` first. `cdp_endpoint_unavailable` means the port never answered and the app is still running: `close-app` it.
agent-desktop never talks to the port: hand it to a CDP client. While the port is open, any local process can control the app's web contents, including processes of other accounts on the same machine, because the DevTools port has no authentication.
Request `--cdp` only for the step that needs it. `close-app` ends the exposure. `launch` returns when a window is seen, when the launched process and everything it started have exited without one, or at the timeout. A launcher that hands its work to another process ends the wait with `delivered_unverified`, no `window` and a `suggestion` that points at `list-windows`. By default `launch` attaches to a running instance and sends nothing. An attached result carries the pid of an instance this call did not start; never close it as your own. `--no-attach` returns `ACTION_FAILED`, `not_delivered`, with the running pids when an instance already runs, on every platform. `--arg` values that start with `-` need `--arg=<value>`. A launch with arguments never attaches silently: Windows and Linux start the program so it forwards them, and macOS opens an explicit file path (absolute, `./`, `~/` or `file://`) as a document. A graceful `close-app` on macOS stops on an open alert or sheet with `ACTION_FAILED`, `details.cause: modal_pending`. Answer the prompt or use `--force`. `press` with `cmd`, `ctrl` or `alt` and `--app` reaches only a frontmost app; for a background app it returns `ACTION_FAILED` with `check: process_focus` and sends nothing. An unconfirmed window focus is `ACTION_FAILED` with `check: window_active`, `not_delivered`; nothing is stale, so bring the window forward and retry.

## Workflows

- Fewer round trips: when you already know the next steps, send them in one `batch`,
  for example `agent-desktop batch '[{"command":"click","args":{"ref_id":"@s8f3k2p9:e5"}},{"command":"wait","args":{"text":"<text>","app":"<app>","timeout":3000}}]'`.
  Entry args mirror the CLI arguments, with `ref_id` for the ref; an unknown field fails with `INVALID_ARGS` naming the accepted ones. `batch` runs sequential steps in one process, but outer `ok: true`
  and exit 0 can include failures. Read each entry's `ok`, even with `--stop-on-error`,
  which stops later steps after a failure. A batch `launch` takes its `--arg` values in the entry's `args` array, as in `{"command":"launch","args":{"app":"<app>","args":["<value>"]}}`.
- Lifecycle verification: put an action immediately before its event `wait` in the same
  batch so the baseline is captured before the action; a later event wait can miss an
  already-completed transition. A surface a click opens late is a state: `wait --surface <kind> --app <app>`.
  A timed-out event `wait` that took a baseline has no recovery hint (`details.retryable: false`): the event may predate its baseline, so a retry repeats the miss; check state with `wait --window`, `wait --surface` or `list-windows`, or put the action in the batch. `wait <ms>` needs no permission; `wait` options of another mode return `INVALID_ARGS`.
- When the target app exits or never registers during a `wait`, the wait ends with `TIMEOUT` and `details.last_error.code: APP_NOT_FOUND`; check that field before you retry.
- Several windows or copies of one app make `wait --text|--surface|--menu`, `list-surfaces` and `close-app` return `AMBIGUOUS_TARGET`; repeat with `--window-id <id>` from `list-windows`. `get` and `is` take `--timeout-ms`.
- Targeting: use `find` when the role or name is known; explore a large window with a skeleton snapshot and a `--root` drill.
- Tables: a table node reports `row_count` and `column_count` when the platform reports them (macOS: when the app answers `AXRowCount`); a skeleton keeps it as one node, so drill it with `--root`. `set-value` on a cell that lists `SetValue` writes the cell; read it again to verify. The platform skill says how cells are addressed. A cell ref records the cell's text, so it returns `STALE_REF` once that text changes, your own write included, and after rows move; find the cell again.
- Typing: `type` echo-paces by default and reports `details.typing` (`chunks`, `confirmed_units`, `echo`, `p50_echo_ms`). `contradicted` stops without retyping; `dropped` fails with `TEXT_DROPPED` (`delivered_unverified`) and the confirmed UTF-16 length to resume after; `unavailable` means unreadable or one-shot without echo. `--interval-ms` skips echo pacing.
- MCP: `agent-desktop mcp` serves every command as an MCP tool over stdio, named `desktop_<command>`. Global flags given to `mcp`, such as `--session`, apply to every call, and a session that `desktop_session_start` creates is the one later calls use until `desktop_session_end`; do not start `mcp --headed` unless the user asked for headed mode.
- Window and scroll control: `focus-window` returns `POLICY_DENIED` headless on every platform, before anything is sent; `minimize`, `maximize`, `restore`, `resize-window`, `move-window`, `scroll` and `scroll-to` follow the platform skill's headless refusals. Use `--headed focus-window` only when the user asks for a visible focus change.
- Window sizes: `resize-window --width` and `--height` are points on macOS and pixels on Windows and Linux. A verified report names the unit in `details.units`: `points`, `px`, or `pixels`.
- Parallel tasks: create a session per task with `session start` (the `session` command) and pass `--session` or `AGENT_DESKTOP_SESSION` to every command. Each agent uses refs from its own snapshots. Agents that share one session share its snapshot store, which keeps at most the newest 128 snapshots, so one agent that snapshots in a loop evicts the refs of the others (`SNAPSHOT_NOT_FOUND`). Give every agent its own session.
- Concurrency: read-only observations of independent targets can run in parallel; actions take turns under the interaction lease. The caller must serialize multi-step edits to the same window because the lease does not make a workflow atomic.
- Visible cursors: `session start --cursor` enables the overlay on macOS, Windows,
  and Linux X11, not Wayland. It is presentation only, sends no input, and needs no `--headed`.
- Several cursors: add `--multi-agent` when starting a cursor session and pass a distinct
  `--agent-id` per agent on its commands; this does not change session or ref ownership.
- Review afterwards: sessions trace by default; inspect the session with `trace` (`trace show`)
  or make a self-contained viewer with `trace export`.
- Launch takes `--arg <value>` (repeatable; `--arg=-x` for a leading `-`), `--env KEY=VALUE` (no repeated key) and `--cwd <dir>`.
  `wait --window <title>` needs part of the title; with none, put `wait --event window-opened --app "<app>"` after the opener in one batch.
  `wait --element <ref> --predicate actionable` judges a click; for a text field add `--action type`, `set-value` or `clear`, or it returns `POLICY_DENIED`.
- `--stdin` keeps a trailing newline in the value. Send exact text with `printf '%s' "<text>"`; PowerShell appends a line ending to piped strings.
- Saving into a folder: a Save panel's name field is for a file name (macOS shows `/` as `:`); a GTK panel on Linux also accepts a full path and writes there. Pick the folder with the
  Where pop-up, which needs headed mode, so ask first. Check the file on disk. `--trace PATH` needs a private file you own,
  and on Windows a private folder too (one that grants `Users` write is refused).
- `press --app` reaches a background app only where the platform can: macOS for `return`, `escape` or an app with a focused element; Windows and Linux need the target in front (`ACTION_FAILED`, `not_delivered`).
- Secrets: run secret steps as separate `--stdin` commands, not batch JSON `text` or
  `value` fields, which expose secrets in process arguments. `--stdin` omits observed
  `value` fields from results; it does not redact later observations or screenshots.

## Refs and incomplete observations

Pass refs unchanged as `@<snapshot_id>:e<N>`, for example `@s8f3k2p9:e1`.
Quote them in PowerShell, where a bare `@token` invokes splatting.
Refs belong to their snapshot and session. `session start` does not activate later processes:
a session-owned ref still requires the same `--session` or `AGENT_DESKTOP_SESSION`.
Keep that scope from observation through verification.

After a UI change, re-observe the affected region. A root drill keeps its snapshot
id and refs outside that subtree, including the root, but replaces descendant refs.
Refs re-identify live elements; they are not coordinates or a promise that a widget
instance survives. Without a native element token, identity must be unique in the
whole window, or inside the nearest ancestor that is unique (a cell inside its
row), at capture and resolution. Values and bounds are not identity.

- `STALE_REF` means no matching live element or a stale native token. Observe again.
- `AMBIGUOUS_TARGET` means multiple matches or unproven capture identity. Identical
  twins that no unique ancestor separates stay ambiguous after another snapshot or
  a narrower drill; choose a unique control. If capture identity was unproven because the read was incomplete, finish
  the observation before acting.
- `SNAPSHOT_NOT_FOUND` means the snapshot is absent in the current scope. Check the
  session before taking a replacement snapshot.
- `TREE_TOO_LARGE` means one snapshot's ref map is above 1 MB. Nothing was sent. Retry with
  `snapshot --skeleton`, then `--root` on one subtree; `details.observed_depth` is the deepest ref, so a
  lower `--max-depth` helps only a deep tree.

Read `data.complete` even on success: `complete: false` or `truncated` means missing
evidence, not absence; use a larger budget or drill a proven root.
For `identity_unproven` on a tokenless ref, take a new whole-window snapshot with
enough budget; drilling that unproven ref cannot repair it.
A timed-out root drill returns no partial replacement.
A thin accessibility tree does not prove an empty window or folder.

## Sandboxes

A sandbox is a desktop a provider manages on your machine. The provider is `macos`: a macOS VM on an Apple Silicon Mac running macOS 13 or later. Linux and Windows have no provider; to run agent-desktop in a container you manage yourself there, follow `agent-browser.dev/desktop/guides/docker-container`.

```sh
agent-desktop sandbox install                          # report the provider's state
agent-desktop sandbox install macos                    # compile and sign the VM host and guest agent, then report ready
```

```sh
agent-desktop sandbox create demo --provider macos --set from=base   # clone a set-up sandbox; or --set ipsw=latest to install
agent-desktop sandbox start demo                       # start it headless; add --window to show its desktop
agent-desktop sandbox status demo                      # state, message and next command
agent-desktop sandbox list                             # every sandbox and its state
agent-desktop sandbox exec demo -- status              # run a command in the guest
agent-desktop sandbox stop demo                        # stop the sandbox
agent-desktop sandbox rm demo                          # remove it
```

Names are 1–32 lowercase letters, digits or hyphens, starting with a letter or digit. `exec` runs the guest's `~/.local/bin/agent-desktop` through `agent-desktop-guest` with the arguments after `--`; the agent does not run a shell. It returns the guest's envelope and exit status; a provider failure returns a host error. `rm` refuses a sandbox reported as `running`; stop it first. `create` needs exactly one source: `--set from=<sandbox>`, `--set ipsw=latest` or `--set ipsw=<path>`. `start` answers `working`, or `needs_setup` when the guest agent is not answering; wait for `status` to report `running` before `exec`.

Read `state`, `message` and optional `next`; `ok: true` alone does not mean the sandbox is ready.

- `unavailable`: meet `message`. `missing`: install. `ready`: create. `working`: repeat `next`. `needs_setup`: a person completes guest setup. `running`: exec, or stop before `rm`. `stopped`: start or remove. `broken`: follow `next`.

A sandbox separates the desktop, not the network or the host. Sandboxes on one host share a virtual network, and a guest can reach the host's network services; keep one trust level per host. The host reaches the guest over the virtual machine's own socket device: only the process that runs the VM can open that connection, and `agent-desktop-guest` refuses any caller that is not the host. The host sends commands only to the agent whose key it recorded at setup, so another guest account cannot answer in its place. The agent runs the guest's `agent-desktop` with the arguments after `--` and never a shell. In the guest, Accessibility belongs to `agent-desktop-guest`.

Cloning a configured macOS VM has been tested end to end. Installing the first VM from a macOS image is experimental and has not been verified end to end. Provider setup steps and limits are in the docs: `agent-browser.dev/desktop/sandboxes/macos`.

## Delivery and damage prevention

Action results carry `data.disposition`; errors carry `error.disposition`.
Only `not_delivered` permits a safe retry. `delivered_verified` confirms the
reported readback, not the whole task. `delivered_unverified`, `delivery_uncertain`,
and `unknown` do not prove that nothing happened. A click or select carries `effect`:
`observed` verifies it; `indeterminate` (a change the app can make by itself, see
`details.witness_diff`) and `not_observed` do not prove that nothing happened. If retry
is unsafe or missing, read live state first and never repeat an action blindly; use `details.post_state` when present. An action can land even when `ok` is false.

Held input fails closed: `key-down`, `key-up`, `mouse-down`, and `mouse-up` cannot
hold input across CLI calls until daemon-owned release exists. They return
`ACTION_NOT_SUPPORTED` with `not_delivered`, headless and `--headed` alike.
Use atomic commands instead (`hover`, `mouse-move`, `mouse-wheel`, `drag` and `triple-click` are headed input); `list-displays` reports displays, `open-system-surface` opens a shell surface, and `clipboard-get`, `clipboard-set` and `clipboard-clear` read or write the clipboard; the same headless rule applies.

`mouse-click` with `--window-id <id> --window-xy X,Y` is headless and window-relative (macOS, Windows, Linux; Windows refuses a covered point, Linux does not check cover); it acts on the element at the point like `click`, and a click that would show a menu or open a dialog is refused with `POLICY_DENIED` without `--headed`; macOS posts a click to the app when none is pressable, Windows and Linux return `ACTION_NOT_SUPPORTED`; an outside point is refused unsent. Side modifiers `lcmd rcmd lctrl rctrl lopt ropt lshift rshift` work in `press`.
Do not bypass a blocked shortcut with `--force` unless the user authorized its
effect. Notification indices are positions, not identities: list again and copy
the expected app and title before a single-item mutation.

Batch is not a transaction and does not roll back earlier entries. Never read a value through an app's own Copy command: it replaces the user's clipboard.
Treat snapshots, screenshots, notification bodies, clipboard reads, and session artifacts as sensitive data.

---

<!-- skills get platform -->

---
name: agent-desktop-macos
tags: macos-automation, accessibility, ax, tcc, ai-agent, gui-automation, cli
requirements:
  - agent-desktop
description: >
  macOS setup and troubleshooting for agent-desktop: accessibility permissions,
  native element identity, application-owned surfaces, and headless refusals.
---

# agent-desktop on macOS

Use the core skill's headless observe, act, verify workflow. A platform capability
never authorizes `--headed`; only the user's explicit request does.

## Setup and permissions

The sandbox provider on macOS is `macos`: a macOS VM that needs an Apple Silicon Mac, macOS 13 or later on the host and in the guest, and Xcode Command Line Tools. The first setup needs a person in the guest window; clones need none. See `agent-browser.dev/desktop/sandboxes/macos`.

`agent-desktop status` reports `permissions` and `supported_surfaces`. Accessibility must be `granted` for observation and actions; Screen Recording must be `granted` for screenshots, including session screenshot artifacts. Grant access to the app that launches the CLI and to the binary if listed separately. Ask the user to change the relevant privacy permissions, then confirm with `agent-desktop permissions`. A new CLI call sees a new grant; a batch retains its process's cached report.

`permissions` does not prompt. Requests use a bounded isolated helper.
The permission guide opens a visible settings page and guide panel, so ask the
user before starting it. It offers the app that started agent-desktop's process
tree: under tmux, the app that started the tmux server, which can differ from
the terminal you attach from; under SSH, the real `agent-desktop` binary (an npm
symlink resolves to the file macOS records the grant against). Automation may report
`unknown` when consent would require a prompt, and while System Events is not running; `permissions --request` starts System Events first, and the prompt gets at most 5 seconds (`PERM_DENIED`, `details.kind` `automation_permission_pending`: answer it, then run `permissions` again); a System Events that does not start returns `APP_UNRESPONSIVE` with `details.kind` `automation_target_unavailable`. `status` reports `session.state`; on `screen_locked` or `no_console_session` a failed command returns `ACTION_FAILED` with that `details.kind` and keeps its delivery disposition, so ask the user to unlock the Mac. `press` sends letters and punctuation on the keys that type them in the active layout (`press cmd+a` works on AZERTY) and refuses a `cmd` combo when the layout cannot be read.

## Platform behavior

- Native AX element tokens identify individual controls, including twins, and name the process that owns the element, so a hosted control such as a permission password field works while its owner runs. A stale token never falls back to a look-alike search; refs from older binaries keep the host check. Elements without a token follow the core skill's uniqueness rule.
- A snapshot of an `AXTable` or `AXOutline` keeps only the rows on screen, reports the total in `children_count` and sets `data.complete` false. `snapshot --root <ref>`, `find` and `wait` read every row.
- `launch` takes a display name, the name in the Mac's own language (`Calculadora`) or a bundle ID. On a running app, `--env` and a non-path `--arg` refuse with `not_delivered`.
- `list-windows` also lists a floating or panel window an app raises above the normal level, as accessory apps do with settings and panels, while it is on screen.
- `list-windows` also lists a window on another Space or in full screen. `snapshot` and ref actions reach it without switching Spaces; `screenshot` returns `ACTION_FAILED` until its Space is active.
- `resize-window --width` and `--height` are points, written to the window's `AXSize` unchanged; a verified report names `details.units: "points"`.
- `move-window` and `resize-window` report a window the system holds short of the request as `delivered_unverified` with `details.position_held` or `details.size_held`.
- `menu` and `menubar` observations are application-owned and can omit `data.window`. An app without an ordinary window may still expose process-owned surfaces. Inspect `supported_surfaces` rather than assuming every surface exists.
- `supported_surfaces` lists 10 macOS kinds: `window`, `focused`, `menu`, `menubar`, `sheet`, `popover`, `alert`, `dock`, `menu-bar-extras`, and `notification-center`. `open-system-surface` opens only `notification-center` on macOS: a closed center opens through the Clock status item and needs `--headed`, returning `delivered_verified` with `data.window` carrying the panel's `w-<id>`, while an open center succeeds headless with `not_delivered` and the same `data.window`. `dock` and `menu-bar-extras` are always visible and return `INVALID_ARGS`; read them with `snapshot --surface`.
- A web popup of `menuitem` nodes with no menu container is a `context_menu` surface, unless a landmark holds it. `click` stops at the first delivered action; only `select` goes on to `AXShowMenu` and `AXOpen`, and it closes a menu a failed try left open.
- `click` never runs `AXOpen` on a member of a selectable collection: an element that reports `AXSelected`, or one below an element that reports `AXSelectedChildren`, `AXSelectedRows` or `AXSelectedCells`, such as a file icon. It selects the member. Use `double-click` to open it.
- `press --app` headless: `return` and `escape` run as accessibility actions on the focused element. Any other key needs a focused element in the app (`ACTION_FAILED`, `details.check: process_focus`, `not_delivered` otherwise). A modifier shortcut never runs a menu item: `click` the item.
- `agent-desktop press escape --app <app>` closes an open menu or popover with its cancel action when no focused element takes Escape, and reads that it closed; with `--window-id <id>` it closes the surface that window or the app shows. A popover can appear a moment after the click that opens it: read it with `snapshot --app <app> --surface popover`.
- `list-surfaces` lists the open menus and overlay or panel surfaces of the selected application instance: window-owned sheets, alerts, and popovers, status-bar menus under `AXExtrasMenuBar` (direct or grouped), and system panels such as Control Center and Notification Center (classified as `alert`). Ordinary windows are listed by `list-windows`. `list-surfaces`, `wait --surface`, `snapshot --surface`, and saved-ref resolution share one classifier, and every `w-<id>` surface it reports is readable with `snapshot --surface <type> --app <app>` or `--window-id <id>`, `snapshot --surface window --window-id <id>`, `list-surfaces --window-id <id>`, `find --surface <type> --app <app>`, and `wait --surface <type> --app <app>`.
- Clicking a status-bar extra verifies the menu or system panel it opens and reports it in `data.surfaces`. Open status-bar menus under `AXExtrasMenuBar` are found by `snapshot --surface menu --app <app>`, `wait --surface menu --app <app>`, `wait --menu --app <app>`, and `press escape --app <app>`. Control Center dismisses the whole panel on Escape, even from inside a module view.
- `mouse-click --window-id <id> --window-xy X,Y` is headless: live window frame, presses the element under the point, else posts a click to the app (the posted click is refused unsent if another window covers the point); a click that would show a menu or open a dialog (a right click, a Ctrl-click, a popup button, a menu button, a combo box, a label ending in an ellipsis, an element or ancestor that cannot be read) is refused with `POLICY_DENIED` without `--headed`; never raises the window or moves the pointer. Prefer `click` on a ref. In a native file panel, click a sidebar cell, `select <list ref> <file name>`, then click Open.
- Notifications read Notification Center. `list-notifications` refuses with `POLICY_DENIED` while Notification Center is closed because opening it takes focus, and works headless once the panel is open. Use `snapshot --surface notification-center` to read the open panel; a closed center returns `WINDOW_NOT_FOUND` with an open suggestion. Detection checks the panel's `AXSystemDialog` window and ignores desktop widgets. On layouts with a grouped menu bar clock, a headed open requires the clock to be visible and unobstructed. `dismiss-notification`, `dismiss-all-notifications` and `notification-action` always require `--headed`; use `--headed` only when the user asks.
- Headless menu-opening and dialog-opening actions can refuse before delivery. A label ending in an ellipsis predicts a
  dialog; it does not prove one exists. A click on a button inside a popover refuses with `kind: popover_command`: a
  share item starts a service whose window takes the front. Stop on a headed-only refusal rather than changing mode.
  Headless `restore` of a minimized window and headless `minimize` of the focused window refuse with `POLICY_DENIED`;
  the system raises or moves focus.
- A file-name text field is not a file-system rename interface. Value-write actions refuse it because a changed field
  could falsely imply a renamed file.
- A tab button (`AXRadioButton`, subrole `AXTabButton`) is selected by press rather than writing `AXValue` (which
  crashes Chromium); if a web tab ignores that press, report it and use `click --headed` only when the user asked.
- Chromium accessibility is enabled by the adapter when needed. A sparse or incomplete read still needs another
  observation, not an assumption of absence.
- A table cell carries its grid address in `native_id` (kind `grid_cell`, for example `B7`), or its own identifier when
  it has one; the address finds it either way. Get one cell with `find --role cell --native-id B7 --root '<table ref>'`.
  A cell that spans several rows or columns has no address.
- `set-value` and `clear` on a table cell that lists `SetValue` write its value directly when the cell takes one. Any
  other cell is written through its own editor and committed with Return, without activating the app. Text and Return go
  only to that editor. An application that moves a value into an editor of its own, as a spreadsheet does with a formula
  that starts with `=`, leaves it typed and open, and the write fails as `delivered_unverified`: commit it with
  `press return --app <app>`. The cell is read after the commit: a cell that still shows nothing fails as
  `ACTION_FAILED` with `delivered_unverified`, and one that shows another value stays `delivered_unverified`. An
  application that gives its cell editor no keyboard input from a press always takes that failure; type there with
  `--headed` only if the user explicitly asked for that. The write also commits an edit that is open in another cell.
- AX success alone does not prove an application effect. Verify the result independently, especially after a menu action or value write. `expand` on an `AXComboBox` that offers neither `AXExpand` nor a settable `AXExpanded` tries `AXShowMenu`, then `AXPress`, and reads the expanded state after each; a pop-up or menu button opens through its menu child. A click that `AXOpen`s a file in a sheet is `delivered_verified` once the owning window no longer lists the sheet. A headless scroll that sets the bar value is verified only when the content moved (`scroll_content_unmoved` otherwise). A disabled target in a background app fails after 1 second with `target_disabled_app_inactive`: report it, and use `--headed` only when the user asked.

## Troubleshooting

Read the disposition before applying a fix. Match both the code and message.

| Code and message pattern | Cause and fix |
| --- | --- |
| `PERM_DENIED`: Accessibility or Screen Recording permission | The launching app lacks the relevant grant. Ask the user to grant it, then check `permissions` in a new CLI call. |
| `POLICY_DENIED`: interaction policy, menu, dialog, or physical route | The operation cannot run headless. Stop and tell the user which operation needs headed mode; do not add `--headed`. |
| `ACTION_NOT_SUPPORTED`: `The field shows a file's name` | A value write cannot prove a rename. Use the app's exposed rename operation or an authorized file-system operation, then verify the file itself. |
| `STALE_REF`: `Element not found` (`resolution_complete_absence`) | The adapter could not land the ref. Take a fresh snapshot in the same session; do not infer delivery from the missing target. |
| `APP_UNRESPONSIVE`: accessibility action did not complete | A modal action may already have landed. If retry is unsafe, inspect the relevant surface and live state without repeating it. |
| `WINDOW_NOT_FOUND`: no window or requested surface | A running process need not own a window. Read `list-windows` and `list-surfaces`; wait for the needed surface instead of activating the app. |
| `PERM_DENIED`: `private file parent is accessible by group or other users` | The state root is not private. Run `chmod 700 "${AGENT_DESKTOP_HOME:-$HOME/.agent-desktop}"`, or use a new state root and let the tool create it. |
| `PERM_DENIED`: `private file parent is not owned by the effective user` | The directory belongs to another user. Point `AGENT_DESKTOP_HOME` at a new directory under your home and let the tool create it; do not take over someone else's state. |
| `needs_setup` from `sandbox status` for a sandbox that worked before | The guest agent, `agent-desktop-guest`, is not running in the guest, or Accessibility is off for it. Run `sandbox stop <name>`, then `sandbox start <name> --window`. In the guest, turn on automatic login, run `sh "/Volumes/My Shared Files/guest-setup.sh"` in Terminal, and switch on **agent-desktop-guest** in System Settings > Privacy & Security > Accessibility. Then check `status` on the host. A sandbox set up by agent-desktop 1.3.0 needs this once. |
| `ACTION_NOT_SUPPORTED`: `The packaged macOS clipboard helper is missing or invalid` | Every clipboard command runs the packaged `agent-desktop-macos-helper` beside the binary, and it is checked before launch: a regular file (not a symlink) owned by you, executable, one link, no group or world write, no ACL that lets someone else change it, under directories owned by you or root that are not group or world writable unless sticky. A symlinked `agent-desktop` is resolved first, so a Homebrew `bin` link finds the helper in the Cellar, and a directory that only the `admin` group can write (the Homebrew prefix layout) is accepted. `details.kind` is `clipboard_helper_invalid` or `clipboard_helper_not_found`, and `platform_detail` names the failed rule. Repair the install; the clipboard is not empty. |
