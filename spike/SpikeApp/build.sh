#!/bin/bash
# Phase 0 throwaway. Builds build/SpikeApp.app with the pinned driver in Contents/Helpers.
# Needs the v1.4.1 driver already unpacked in build/agent-desktop/v1.4.1/aarch64/ (checked
# against third_party/agent-desktop.lock) and SIGN_ID set to an Apple Development identity:
# the Accessibility grant follows the signature, so an ad hoc signature is no test.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DRV="$ROOT/build/agent-desktop/v1.4.1/aarch64"
APP="$ROOT/build/SpikeApp.app"
: "${SIGN_ID:?set SIGN_ID to an Apple Development identity (security find-identity -v -p codesigning)}"
for f in agent-desktop agent-desktop-macos-helper; do
  [ -x "$DRV/$f" ] || { echo "missing $DRV/$f: unpack the pinned archive first"; exit 1; }
  want="$(awk -v f="$f" '$1=="aarch64" && $2==f {print $3}' "$ROOT/third_party/agent-desktop.lock")"
  have="$(shasum -a 256 "$DRV/$f" | cut -d' ' -f1)"
  [ "$want" = "$have" ] || { echo "$f does not match third_party/agent-desktop.lock"; exit 1; }
done
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Helpers"
swiftc -O -target arm64-apple-macos26.0 "$ROOT/spike/SpikeApp/main.swift" -o "$APP/Contents/MacOS/SpikeApp"
cp "$DRV/agent-desktop" "$DRV/agent-desktop-macos-helper" "$APP/Contents/Helpers/"
BUNDLE_ID="$(awk -F' = ' '$1=="BUNDLE_ID"{print $2}' "$ROOT/App.xcconfig")"
: "${BUNDLE_ID:?BUNDLE_ID missing from App.xcconfig}"
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID.spike</string>
  <key>CFBundleName</key><string>SpikeApp</string>
  <key>CFBundleExecutable</key><string>SpikeApp</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.0.1</string>
  <key>LSMinimumSystemVersion</key><string>26.0</string>
  <key>LSUIElement</key><true/>
</dict></plist>
EOF
# Inside out: helpers first, then the app, all with the hardened runtime as the release will be.
codesign --force --options runtime --sign "$SIGN_ID" "$APP/Contents/Helpers/agent-desktop-macos-helper"
codesign --force --options runtime --sign "$SIGN_ID" "$APP/Contents/Helpers/agent-desktop"
codesign --force --options runtime --sign "$SIGN_ID" "$APP"
codesign --verify --deep --strict "$APP"
echo "built $APP"
