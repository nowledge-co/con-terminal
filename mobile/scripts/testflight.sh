#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../ios"
: "${MOBILE_VERSION:?}" "${BUILD_NUMBER:?}" "${APPLE_TEAM_ID:?}" "${ASC_KEY_ID:?}" "${ASC_ISSUER_ID:?}" "${ASC_API_KEY_BASE64:?}"
[[ "$MOBILE_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$BUILD_NUMBER" =~ ^[1-9][0-9]*$ ]]
if ruby ../scripts/distribute-testflight.rb --probe; then
  echo "Build already uploaded. Continuing with public distribution."
  exit 0
else
  status=$?
  [[ "$status" == 10 ]] || exit "$status"
fi
[[ "${RUNNER_ENVIRONMENT:-}" == "github-hosted" ]] || { echo "Use a GitHub-hosted macOS runner for CI signing." >&2; exit 1; }
umask 077
stage=$(mktemp -d)
keychain="$stage/signing.keychain-db"
profile_dir="$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"
cleanup() {
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -rf "$stage"
}
trap cleanup EXIT
printf '%s' "${IOS_DISTRIBUTION_P12:?}" | base64 -D > "$stage/identity.p12"
printf '%s' "${IOS_DISTRIBUTION_PROFILE:?}" | base64 -D > "$stage/ci.mobileprovision"
security cms -D -i "$stage/ci.mobileprovision" > "$stage/profile.plist"
profile_id=$(plutil -extract UUID raw "$stage/profile.plist")
profile_name=$(plutil -extract Name raw "$stage/profile.plist")
mkdir -p "$profile_dir"
install -m 600 "$stage/ci.mobileprovision" "$profile_dir/$profile_id.mobileprovision"
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$stage/identity.p12" -k "$keychain" -P "${IOS_DISTRIBUTION_PASSWORD:?}" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null
# This script runs on an ephemeral GitHub-hosted macOS runner.
security list-keychains -d user -s "$keychain" "$HOME/Library/Keychains/login.keychain-db"
export CON_IOS_PROFILE_NAME="$profile_name"
printf '%s' "$ASC_API_KEY_BASE64" | base64 -D > "$stage/key.p8"
auth=(-allowProvisioningUpdates -authenticationKeyPath "$stage/key.p8" -authenticationKeyID "$ASC_KEY_ID" -authenticationKeyIssuerID "$ASC_ISSUER_ID")
xcodegen generate
xcodebuild -scheme ConMobile -configuration Release -destination 'generic/platform=iOS' \
  -archivePath "$stage/con.xcarchive" "DEVELOPMENT_TEAM=$APPLE_TEAM_ID" "MARKETING_VERSION=$MOBILE_VERSION" \
  "CURRENT_PROJECT_VERSION=$BUILD_NUMBER" CODE_SIGN_STYLE=Manual "CODE_SIGN_IDENTITY=Apple Distribution" "PROVISIONING_PROFILE_SPECIFIER=$profile_name" archive
python3 ../scripts/check-ios-archive.py "$stage/con.xcarchive"
python3 - "$stage/export.plist" <<'PY'
import os, plistlib, sys
with open(sys.argv[1], "wb") as f:
    plistlib.dump(dict(method="app-store-connect", destination="upload", signingStyle="manual",
                       provisioningProfiles={"co.nowledge.terminal.mobile":os.environ["CON_IOS_PROFILE_NAME"]},
                       signingCertificate="Apple Distribution",
                       teamID=os.environ["APPLE_TEAM_ID"], manageAppVersionAndBuildNumber=False), f)
PY
PATH=/usr/bin:/bin:/usr/sbin:/sbin xcodebuild -exportArchive -archivePath "$stage/con.xcarchive" -exportPath "$stage/export" \
  -exportOptionsPlist "$stage/export.plist" "${auth[@]}"
