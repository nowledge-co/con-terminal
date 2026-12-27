#!/usr/bin/env bash
set -euo pipefail
source "$(dirname "$0")/common.sh"

unset APPLE_NOTARY_KEY_ID APPLE_NOTARY_ISSUER_ID
APPLE_ID=test APPLE_TEAM_ID=test APPLE_APP_SPECIFIC_PASSWORD=test CON_SKIP_NOTARIZATION=0
xcrun() {
  case "$2" in
    submit) printf '{"id":"fixture","status":"%s"}' "$response" ;;
    log) printf '{"issues":[{"message":"invalid signature"}]}' ;;
    *) return 1 ;;
  esac
}

response=Accepted
notarytool_submit 'con Beta.zip'
response=Invalid
if output="$(notarytool_submit 'con Beta.dmg')"; then
  fail 'invalid submission reached stapling'
fi
[[ "$output" == *'invalid signature'* ]] || fail 'missing notarization diagnosis'
