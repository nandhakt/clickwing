# ClickWing. `make test` is what CI runs; run it before every commit.
# Needs: the Rust toolchain in rust-toolchain.toml, gitleaks and cargo-deny.
.PHONY: test secrets-scan fmt lint unit deny

test: secrets-scan fmt lint unit deny

secrets-scan:  ## no secret in any commit
	gitleaks git --no-banner --redact .

fmt:
	cargo fmt --all --check

lint:
	CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --locked -- -D warnings

unit:
	cargo test --workspace --locked

deny:  ## advisories, licences, crate sources
	cargo deny check
