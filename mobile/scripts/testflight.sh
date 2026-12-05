#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../ios"
: "${MOBILE_VERSION:?}" "${BUILD_NUMBER:?}" "${APPLE_TEAM_ID:?}" "${ASC_KEY_ID:?}" "${ASC_ISSUER_ID:?}" "${ASC_API_KEY_BASE64:?}"
[[ "$MOBILE_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$BUILD_NUMBER" =~ ^[1-9][0-9]*$ ]]
umask 077
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
printf '%s' "$ASC_API_KEY_BASE64" | base64 -D > "$stage/key.p8"
auth=(-allowProvisioningUpdates -authenticationKeyPath "$stage/key.p8" -authenticationKeyID "$ASC_KEY_ID" -authenticationKeyIssuerID "$ASC_ISSUER_ID")
xcodegen generate
xcodebuild -scheme ConMobile -configuration Release -destination 'generic/platform=iOS' \
  -archivePath "$stage/con.xcarchive" "DEVELOPMENT_TEAM=$APPLE_TEAM_ID" "MARKETING_VERSION=$MOBILE_VERSION" \
  "CURRENT_PROJECT_VERSION=$BUILD_NUMBER" CODE_SIGN_STYLE=Automatic "${auth[@]}" archive
python3 - "$stage/export.plist" <<'PY'
import os, plistlib, sys
with open(sys.argv[1], "wb") as f:
    plistlib.dump(dict(method="app-store-connect", destination="upload", signingStyle="automatic",
                       teamID=os.environ["APPLE_TEAM_ID"], manageAppVersionAndBuildNumber=False,
                       testFlightInternalTestingOnly=True), f)
PY
xcodebuild -exportArchive -archivePath "$stage/con.xcarchive" -exportPath "$stage/export" \
  -exportOptionsPlist "$stage/export.plist" "${auth[@]}"
