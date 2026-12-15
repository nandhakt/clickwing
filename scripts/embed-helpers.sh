#!/bin/bash
# Puts the bridge and the pinned driver in the app's Contents/Helpers and signs them. Run by
# Xcode after it builds the app. It copies the driver and never runs it.
set -euo pipefail
cd "$(dirname "$0")/.."
app="$TARGET_BUILD_DIR/$CONTENTS_FOLDER_PATH"
helpers="$app/Helpers"
lock=third_party/agent-desktop.lock
version=$(awk '$1=="version"{print $2}' "$lock")
from="build/agent-desktop/$version/aarch64"
rm -rf "$helpers"; mkdir -p "$helpers"
sign() {  # file, identifier
  codesign --force --options runtime --timestamp=none --identifier "$2" \
    --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" "$1"
}
cp mac/Generated/lib/clickwing-mcp "$helpers/"
sign "$helpers/clickwing-mcp" "$BUNDLE_ID.mcp"
if [ -d "$from" ]; then
  awk '$1=="aarch64" && $2 !~ /dylib$/ {print $2, $3}' "$lock" | while read -r file sha; do
    echo "$sha  $from/$file" | shasum -a 256 -c - >/dev/null || {
      echo "error: $from/$file is not the pinned driver"; exit 1; }
    cp "$from/$file" "$helpers/"
    sign "$helpers/$file" "$BUNDLE_ID.$file"
  done
elif [ "$CONFIGURATION" = Release ]; then
  echo "error: missing $from: unpack the pinned archive ($lock)"; exit 1
else
  echo "warning: built without the driver: missing $from ($lock). The app cannot act."
fi
# Test-only parts never ship (AGENTS.md).
if grep -rlq CLICKWING_TEST_ONLY "$app"; then
  echo "error: a test-only part is in the app"; exit 1
fi
