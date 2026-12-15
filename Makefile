# ClickWing. `make test` is what CI runs; run it before every commit.
# Needs: the Rust toolchain in rust-toolchain.toml, gitleaks and cargo-deny.
.PHONY: test secrets-scan door fmt lint unit deny test-integration test-engine

test: secrets-scan door fmt lint unit deny

secrets-scan:  ## no secret in any commit
	gitleaks git --no-banner --redact .

door:  ## rule 1: only the driver wrapper and the session reach the driver
	scripts/check-driver-door.sh

fmt:
	cargo fmt --all --check

lint:
	CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --locked -- -D warnings

unit:
	cargo test --workspace --locked

deny:  ## advisories, licences, crate sources
	cargo deny check

# The tests that need Accessibility and a real FixtureApp: every ignored test, then every
# fixture scenario through the core with a scripted shell. Not run by CI.
DRIVER := build/agent-desktop/$(shell awk '$$1=="version"{print $$2}' third_party/agent-desktop.lock)/aarch64/agent-desktop
test-integration:
	@test -x $(DRIVER) || { echo "missing $(DRIVER): unpack the pinned archive (third_party/agent-desktop.lock)"; exit 1; }
	@test -n "$$SIGN_ID" || { echo "set SIGN_ID to the hash of a codesigning identity with a team (AT-14)"; exit 1; }
	fixture/FixtureApp/build.sh
	cargo test --workspace --locked -- --ignored
	cargo run -q -p clickwing-cli --locked -- $(DRIVER) fixture/scenarios/*.toml

# AT-03 and AT-13 on the person's own Claude Code: uses their plan, so never run by CI or by
# test-integration. Needs what test-integration needs, minus SIGN_ID, and a signed-in claude.
test-engine:
	@test -x $(DRIVER) || { echo "missing $(DRIVER): unpack the pinned archive (third_party/agent-desktop.lock)"; exit 1; }
	fixture/FixtureApp/build.sh
	cargo build -q -p clickwing-mcp --locked
	cargo run -q -p clickwing-cli --locked -- $(DRIVER) --bridge target/debug/clickwing-mcp fixture/tasks/*.toml
