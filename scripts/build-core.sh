#!/bin/bash
# Builds the Rust core and the bridge, and writes the Swift side of the core to mac/Generated/.
# Xcode runs it before it compiles the app (CONFIGURATION is Xcode's: Debug or Release).
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
profile=dev dir=debug
[ "${CONFIGURATION:-Debug}" = Release ] && profile=release dir=release
# Xcode's own variables must not reach the build of the host tools.
run() { env -u SDKROOT -u CPATH -u LIBRARY_PATH "$@"; }
# The test policy reaches the gate only through this feature: it must never be in the app.
if run cargo tree --locked -p clickwing-ffi -e features | grep -q test-overlay; then
  echo "error: the test-overlay feature is on in the app's core"; exit 1
fi
run cargo build --locked --profile "$profile" -p clickwing-ffi -p clickwing-mcp
run cargo run -q --locked -p clickwing-ffi --features bindgen --bin uniffi-bindgen -- \
  generate "target/$dir/libclickwing_ffi.a" --language swift --no-format --out-dir target/swift
mkdir -p mac/Generated
# Copied only when changed, so that an unchanged core does not recompile the app.
for f in clickwing_ffi.swift clickwing_ffiFFI.h; do
  cmp -s "target/swift/$f" "mac/Generated/$f" || cp "target/swift/$f" "mac/Generated/$f"
done
# Where the linker looks, whatever the configuration.
mkdir -p mac/Generated/lib
cp -c "target/$dir/libclickwing_ffi.a" "target/$dir/clickwing-mcp" mac/Generated/lib/
