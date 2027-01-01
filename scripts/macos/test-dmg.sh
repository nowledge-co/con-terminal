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
if python3 "$SCRIPT_DIR/resource-names.py" --check "$app" 2>"$tmp/error"; then
  fail "accepted a resource name Finder changes"
fi
grep -q 'Finder may rename sealed resource' "$tmp/error"
python3 "$SCRIPT_DIR/resource-names.py" "$app"
# Existing NFC theme references must still resolve on macOS.
grep -qx theme "$app/Contents/Resources/ghostty/themes/Wixárika"
codesign -fs - "$app"

CON_APP_BUNDLE_PATH="$app"
CON_DIST_ROOT="$tmp"
CON_APP_NAME="con Beta"
CON_DMG_PATH="$tmp/test.dmg"
archive="$tmp/test.zip"
# Simulate a ticket added only after submission. Validate the extracted
# artifact, not the original bundle that always has the ticket.
(
  fixture="$tmp"
  have_notary_credentials() { return 0; }
  notarytool_submit() { [[ "$1" != "$archive" && -f "$1" ]]; }
  run_stapler() {
    case "$1" in
      staple) touch "$3/Contents/CodeResources" ;;
      validate) [[ "$2" != "$app" && -f "$2/Contents/CodeResources" ]] && touch "$fixture/verified" ;;
    esac
  }
  CON_SKIP_NOTARIZATION=0
  package_app_zip "$app" "$archive"
  [[ -f "$tmp/verified" ]]
)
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
