#!/usr/bin/env bash
# Exercise the app test binary without launching the GUI or using a real profile.
set -euo pipefail
umask 077
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
root=$(cd "$root" && pwd -P)
mkdir "$root/private-home"
cargo test --locked -p con --bin con --no-run --message-format=json-render-diagnostics > "$root/build.jsonl"
probe=$(python3 - "$root/build.jsonl" <<'PY'
import json, sys
with open(sys.argv[1]) as manifest:
    (binary,) = [row["executable"] for row in map(json.loads, manifest)
                 if row.get("executable") and row["target"]["name"] == "con" and row["profile"]["test"]]
print(binary)
PY
)
bundle() {
  local app="$root/$1.app" channel=$2
  mkdir -p "$app/Contents/MacOS"
  cp "$probe" "$app/Contents/MacOS/con"
  local plist="$app/Contents/Info.plist"
  plutil -create xml1 "$plist"
  plutil -insert CFBundleExecutable -string con "$plist"
  plutil -insert CFBundlePackageType -string APPL "$plist"
  plutil -insert CFBundleIdentifier -string "co.nowledge.con.rehearsal.$channel" "$plist"
  plutil -insert ConReleaseChannel -string "$channel" "$plist"
  codesign --force --options runtime --timestamp=none --sign "${APPLE_SIGNING_IDENTITY:--}" "$app"
  codesign --verify --strict "$app"
}
bundle 'con Beta' beta
bundle con stable
boot() {
  echo "Testing $1 ($2)"
  env -i PATH=/usr/bin:/bin HOME="$root/private-home" TMPDIR="$root" \
    CON_REHEARSAL_ROOT="$root" CON_REHEARSAL_PHASE="$2" \
    "$root/$1.app/Contents/MacOS/con" --ignored --exact channel_continuity::channel_boot |
    tee "$root/result"
  grep -q 'test result: ok. 1 passed' "$root/result"
}
boot 'con Beta' seed
boot con switch
boot 'con Beta' return
boot con revoke
boot 'con Beta' rollback
