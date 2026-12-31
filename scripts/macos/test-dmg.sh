#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
app="$tmp/con Beta.app"
mkdir -p "$app/Contents/MacOS"
cp /usr/bin/true "$app/Contents/MacOS/con"
cp /usr/bin/true "$app/Contents/MacOS/con-cli"
printf '<plist version="1.0"><dict><key>CFBundleExecutable</key><string>con</string><key>CFBundleIdentifier</key><string>co.nowledge.test</string><key>CFBundlePackageType</key><string>APPL</string></dict></plist>' >"$app/Contents/Info.plist"
mkdir -p "$app/Contents/Resources/ghostty/themes"
echo theme > "$app/Contents/Resources/ghostty/themes/Wixárika"
codesign -fs - "$app"

CON_APP_BUNDLE_PATH="$app"
CON_DIST_ROOT="$tmp"
CON_APP_NAME="con Beta"
CON_DMG_PATH="$tmp/test.dmg"
archive="$tmp/test.zip"
ditto -c -k --keepParent "$app" "$archive"
package_dmg
verify_packaged_app "$CON_DMG_PATH" "$app" "$archive"

for relative in MacOS/con MacOS/con-cli Info.plist; do
  file="$app/Contents/$relative"
  mv "$file" "$tmp/original"
  printf 'different' > "$file"
  if verify_payload_pair "$archive" "$app" >"$tmp/error" 2>&1; then
    fail "accepted mismatched $relative"
  fi
  grep -Fq "ZIP and DMG differ at $relative" "$tmp/error"
  mv "$tmp/original" "$file"
done
