#!/bin/bash
# CLICKWING_TEST_ONLY. Builds build/FixtureApp.app from main.swift and the hostile pages in
# fixture/pages. No Xcode project: one file, one bundle. Never shipped.
# SIGN_ID is a codesigning identity (name or hash); the default "-" signs ad hoc, which is
# enough for the fixture because it needs no macOS permission.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
APP="$ROOT/build/FixtureApp.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp -R "$ROOT/fixture/pages" "$APP/Contents/Resources/pages"
swiftc -O -target arm64-apple-macos26.0 "$ROOT/fixture/FixtureApp/main.swift" -o "$APP/Contents/MacOS/FixtureApp"
BUNDLE_ID="$(awk -F' = ' '$1=="BUNDLE_ID"{print $2}' "$ROOT/App.xcconfig")"
: "${BUNDLE_ID:?BUNDLE_ID missing from App.xcconfig}"
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID.fixture</string>
  <key>CFBundleName</key><string>FixtureApp</string>
  <key>CFBundleExecutable</key><string>FixtureApp</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.0.1</string>
  <key>LSMinimumSystemVersion</key><string>26.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
codesign --force --sign "${SIGN_ID:--}" "$APP"
echo "built $APP"
