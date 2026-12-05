#!/usr/bin/env bash
# Use a dedicated emulator with no prior con debug installation.
set -euo pipefail
: "${ANDROID_SERIAL:?Set ANDROID_SERIAL to a dedicated emulator}"
[[ "$ANDROID_SERIAL" == emulator-* ]]
cd "$(dirname "$0")/../android"
gradle="${GRADLE:-gradle}"
pkg=co.nowledge.terminal.mobile.debug
if adb shell pm path "$pkg" | grep -q '^package:'; then
    echo "Use a clean emulator to avoid overwriting an existing installation." >&2
    exit 1
fi
stage=$(mktemp -d)
cleanup() {
    adb uninstall "$pkg.test" >/dev/null 2>&1 || true
    adb uninstall "$pkg" >/dev/null 2>&1 || true
    rm -rf "$stage"
}
trap cleanup EXIT
"$gradle" :app:assembleDebug :app:assembleDebugAndroidTest -PbuildNumber=1
adb install app/build/outputs/apk/debug/app-debug.apk
adb install app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
"$gradle" :app:assembleDebug -PbuildNumber=2
adb shell -T "run-as $pkg sh -c 'cat > cache/candidate.apk'" < app/build/outputs/apk/debug/app-debug.apk
adb shell am instrument -w "$pkg.test/co.nowledge.terminal.mobile.UpdateProbe" | tee "$stage/result"
grep -q 'Verified signed upgrade' "$stage/result"
adb exec-out run-as "$pkg" cat cache/app-updates/update-2.apk > "$stage/verified.apk"
adb install -r "$stage/verified.apk"
adb shell dumpsys package "$pkg" | grep 'versionCode=2 '
