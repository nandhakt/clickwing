# Decisions

Where the code departs from `specs/ClickWing build spec.md`, or settles something the spec leaves open. One entry per decision, in the same commit as the change. Changes to the tool contract, the gate or the prompt change the spec first, not this file.

## D1. Two more crates than the spec's layout (2026-12-15)

`ffi/` (the UniFFI library and bindings) and `cli/` (a headless runner with a scripted shell, for integration tests and the benchmark) will sit beside `core/` and `bridge/`. Each is created by the milestone that first needs it: `cli/` at M6, `ffi/` at M12. Keeping UniFFI out of `core/` lets the core's tests run without a Mac.

## D2. `CLAUDE.md` is a symlink to `AGENTS.md` (2026-12-15)

The spec says both files carry the layout, the commands and the six rules. One file with a link cannot drift.

## D3. CI runs on Linux until the Mac app exists (2026-12-15)

The spec's CI builds Swift on a fixed Xcode. Until M12 there is no Swift to build and the core is platform-neutral, so CI runs `make test` on Linux, where a private repository's minutes cost a tenth of macOS minutes. A macOS job with a fixed Xcode version joins at M12.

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
