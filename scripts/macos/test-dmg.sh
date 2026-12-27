#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
app="$tmp/con Beta.app"
mkdir -p "$app/Contents/MacOS"
cp /usr/bin/true "$app/Contents/MacOS/con"
printf '<plist version="1.0"><dict><key>CFBundleExecutable</key><string>con</string><key>CFBundleIdentifier</key><string>co.nowledge.test</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>' >"$app/Contents/Info.plist"
mkdir -p "$app/Contents/Resources/ghostty/themes"
echo theme > "$app/Contents/Resources/ghostty/themes/Wixárika"
codesign -fs - "$app"

CON_APP_BUNDLE_PATH="$app"
CON_DIST_ROOT="$tmp"
CON_APP_NAME="con Beta"
CON_DMG_PATH="$tmp/test.dmg"
package_dmg
verify_packaged_app "$CON_DMG_PATH" "$app"
