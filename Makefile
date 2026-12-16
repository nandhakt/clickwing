# ClickWing. `make test` is what CI runs; run it before every commit.
# Needs: a Mac with the Xcode in .github/workflows/ci.yml, the Rust toolchain in
# rust-toolchain.toml, gitleaks and cargo-deny.
.PHONY: test secrets-scan door design fmt lint unit deny mac dev screenshots test-integration panel-check test-engine bench

test: secrets-scan door design fmt lint unit deny mac

secrets-scan:  ## no secret in any commit
	gitleaks git --no-banner --redact .

door:  ## rule 1: only the driver wrapper and the session reach the driver
	scripts/check-driver-door.sh

design:  ## rule 6: no raw colours or sizes in views; the generated tokens match tokens.json
	scripts/check-design.sh

fmt:
	cargo fmt --all --check

lint:
	CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --locked -- -D warnings

unit:
	cargo test --workspace --locked
	fixture/ollama-recorder.py --self-test
	fixture/panel-check.py --self-test

deny:  ## advisories, licences, crate sources
	cargo deny check

XCODE := xcodebuild -quiet -project mac/ClickWing.xcodeproj -scheme ClickWing -derivedDataPath build/xcode
APP := build/xcode/Build/Products/Debug/ClickWing.app
mac:  ## build the app with the core in it, and run its tests
	$(XCODE) test

dev:  ## build the app and open it
	@! pgrep -xq ClickWing || { echo "quit ClickWing first: an open one would stay the old build"; exit 1; }
	$(XCODE) build
	open $(APP)

screenshots:  ## every panel and Settings section, light and dark, in build/screenshots/
	TEST_RUNNER_CLICKWING_SHOTS=$(CURDIR)/build/screenshots $(XCODE) test -only-testing:ClickWingTests/Screenshots

# The tests that need Accessibility and a real FixtureApp: every ignored test, then every
# fixture scenario through the core with a scripted shell. Not run by CI.
DRIVER := build/agent-desktop/$(shell awk '$$1=="version"{print $$2}' third_party/agent-desktop.lock)/aarch64/agent-desktop
test-integration:
	@test -x $(DRIVER) || { echo "missing $(DRIVER): unpack the pinned archive (third_party/agent-desktop.lock)"; exit 1; }
	@test -n "$$SIGN_ID" || { echo "set SIGN_ID to the hash of a codesigning identity with a team (AT-14)"; exit 1; }
	fixture/FixtureApp/build.sh
	cargo test --workspace --locked -- --ignored
	cargo run -q -p clickwing-cli --locked -- $(DRIVER) fixture/scenarios/*.toml

# The trusted panels, which only a person can answer: AT-07, AT-08, AT-19, AT-29 and Safari. It
# posts made-up clicks and keys at the panel (AT-08), so nobody else may use the Mac meanwhile.
# ClickWing uses no app that names no team, so the fixture apps are signed as ClickWing itself is.
panel-check: dev
	@name="$$(codesign -dvv $(APP) 2>&1 | sed -n 's/^Authority=//p' | head -1)"; \
	id="$$(security find-identity -v -p codesigning | grep -F "\"$${name:-none}\"" | awk 'NR==1 {print $$2}')"; \
	test -n "$$id" || { echo "ClickWing is signed ad hoc: name a signing identity in mac/Local.xcconfig"; exit 1; }; \
	SIGN_ID="$$id" fixture/FixtureApp/build.sh
	mkdir -p build/PostInput.app/Contents/MacOS
	plutil -create xml1 build/PostInput.app/Contents/Info.plist
	plutil -insert CFBundleIdentifier -string "$$(awk -F' = ' '$$1=="BUNDLE_ID"{print $$2}' App.xcconfig).fixture.postinput" build/PostInput.app/Contents/Info.plist
	plutil -insert CFBundleExecutable -string PostInput build/PostInput.app/Contents/Info.plist
	swiftc -swift-version 5 -target arm64-apple-macos26.0 fixture/PostInput/main.swift -o build/PostInput.app/Contents/MacOS/PostInput
	fixture/panel-check.py

# AT-03 and AT-13 on a real engine, so never run by CI or by test-integration. By default the
# person's own Claude Code (uses their plan; needs a signed-in claude). CLICKWING_ENGINE=anthropic,
# openai or openrouter uses the key saved for it (AGENTS.md, Commands) and is billed;
# ollama needs Ollama running. CLICKWING_MODEL names the model. Needs what test-integration
# needs, minus SIGN_ID.
test-engine:
	@test -x $(DRIVER) || { echo "missing $(DRIVER): unpack the pinned archive (third_party/agent-desktop.lock)"; exit 1; }
	fixture/FixtureApp/build.sh
	cargo build -q -p clickwing-mcp --locked
	cargo run -q -p clickwing-cli --locked -- $(DRIVER) --bridge target/debug/clickwing-mcp fixture/tasks/*.toml

# AT-25: ten commands that need no model, five times each, and how long each stage took. With
# CLICKWING_ENGINE set, also the ten AT-03 tasks five times each on that engine (claude uses the
# person's plan, a key is billed). FixtureApp comes to the front and keys go to it, so nobody may
# use the Mac meanwhile.
bench:
	@test -x $(DRIVER) || { echo "missing $(DRIVER): unpack the pinned archive (third_party/agent-desktop.lock)"; exit 1; }
	fixture/FixtureApp/build.sh
	cargo build -q --release -p clickwing-mcp --locked
	cargo run -q --release -p clickwing-cli --locked -- $(DRIVER) --bridge target/release/clickwing-mcp --bench fixture/tasks/at03-*.toml
