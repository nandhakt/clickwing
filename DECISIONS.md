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

Left off for now: CodeQL, AI scanning, Dependabot version updates and automatic dependency submission. Version updates and CodeQL for Rust are to be proposed when the first real dependency arrives.

Because of the required check, a commit is pushed to a short-lived branch first, `test` must pass there, and only then is the same commit pushed to `main` as a fast-forward; the branch is then deleted. `ci.yml` therefore runs on a push to any branch, not only `main`. Dependabot security pull requests are for the maintainer to merge.
