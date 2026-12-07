#!/usr/bin/env bash
set -euo pipefail
: "${KEYSTORE_BASE64:?}" "${CON_ANDROID_STORE_PASSWORD:?}" "${CON_ANDROID_KEY_ALIAS:?}" "${CON_ANDROID_KEY_PASSWORD:?}"
: "${MOBILE_VERSION:?}" "${BUILD_NUMBER:?}" "${UPDATE_NOTES:?Provide release notes for the update prompt}"
[[ "$MOBILE_VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$BUILD_NUMBER" =~ ^[1-9][0-9]{0,9}$ ]]
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
umask 077
export CON_ANDROID_KEYSTORE="$stage/signing.jks"
printf '%s' "$KEYSTORE_BASE64" | base64 --decode > "$CON_ANDROID_KEYSTORE"
repo=nowledge-co/con-terminal
tag="android-build-$BUILD_NUMBER"
source_sha="${SOURCE_SHA:-$GITHUB_SHA}"
# A failed network read must never be interpreted as an empty feed.
gh api "repos/$repo/git/trees/gh-pages?recursive=1" > "$stage/tree"
jq -e '.truncated == false' "$stage/tree" >/dev/null
sha=$(jq -r '.tree[] | select(.path=="mobile/android.json") | .sha' "$stage/tree")
if [[ -n "$sha" ]]; then
  previous=$(gh api "repos/$repo/git/blobs/$sha" --jq .content | base64 --decode | jq -er '.versionCode')
  if (( BUILD_NUMBER <= previous )); then
    echo "Android update feed already serves build $previous."
    exit 0
  fi
fi
if gh release view "$tag" --repo "$repo" >/dev/null 2>&1; then
  published_sha=$(gh api "repos/$repo/commits/$tag" --jq .sha)
  [[ "$published_sha" = "$source_sha" ]] || { echo "Existing Android tag points to another commit."; exit 1; }
  gh release download "$tag" --repo "$repo" --pattern con-mobile.apk --dir "$stage"
else
  gradle -p mobile/android :app:assembleRelease "-PbuildNumber=$BUILD_NUMBER" "-PmobileVersion=$MOBILE_VERSION"
  cp mobile/android/app/build/outputs/apk/release/app-release.apk "$stage/con-mobile.apk"
  "$ANDROID_HOME/build-tools/35.0.0/apksigner" verify --verbose "$stage/con-mobile.apk"
  printf '%s\n' "$UPDATE_NOTES" > "$stage/notes"
  gh release create "$tag" "$stage/con-mobile.apk" --repo "$repo" --target "$source_sha" --latest=false --prerelease \
    --title "con for Android $MOBILE_VERSION ($BUILD_NUMBER)" --notes-file "$stage/notes"
fi
python3 mobile/scripts/android-feed.py "$stage/con-mobile.apk" "$MOBILE_VERSION" "$BUILD_NUMBER" "$UPDATE_NOTES" > "$stage/feed"
# Only point clients at a published, immutable asset with the expected digest.
digest=$(gh api "repos/$repo/releases/tags/$tag" --jq '.assets[] | select(.name=="con-mobile.apk") | .digest')
[[ "$digest" = "sha256:$(jq -r .sha256 "$stage/feed")" ]]
args=()
if [[ -n "$sha" ]]; then args+=(-f "sha=$sha"); fi
gh api --method PUT "repos/$repo/contents/mobile/android.json" -f branch=gh-pages \
  -f "message=chore(android): publish build $BUILD_NUMBER feed" -f "content=$(base64 -w0 "$stage/feed")" "${args[@]}" >/dev/null
