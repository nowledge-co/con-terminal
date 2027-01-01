#!/usr/bin/env bash

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

log() {
  printf '[macos-release] %s\n' "$*"
}

fail() {
  printf '[macos-release] ERROR: %s\n' "$*" >&2
  exit 1
}

require_cmd() {
  local cmd="$1"
  command -v "$cmd" >/dev/null 2>&1 || fail "missing required command: $cmd"
}

# Apple's submission ZIP predates stapling and must never be published.
package_app_zip() (
  local app="$1" archive="$2" tmp
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  if [[ "${CON_SKIP_NOTARIZATION:-0}" != "1" ]] && have_notary_credentials; then
    ditto -c -k --keepParent "$app" "$tmp/submission.zip"
    notarytool_submit "$tmp/submission.zip"
    run_stapler staple -v "$app"
  elif [[ "${CON_REQUIRE_NOTARIZATION:-0}" == "1" ]]; then
    fail "Release requires app notarization"
  fi
  ditto -c -k --keepParent "$app" "$archive"
  ditto -x -k "$archive" "$tmp/extracted"
  local extracted="$tmp/extracted/$(basename "$app")"
  python3 "$SCRIPT_DIR/resource-names.py" --check "$extracted"
  codesign --verify --deep --strict "$extracted"
  if [[ "${CON_SKIP_NOTARIZATION:-0}" != "1" ]] && have_notary_credentials; then
    run_stapler validate "$extracted"
  fi
)

# Compare the executable payload independently of the container signatures.
verify_payload_pair() {
  local archive="$1" packaged="$2" relative
  for relative in MacOS/con MacOS/con-cli Info.plist; do
    unzip -p "$archive" "$(basename "$packaged")/Contents/$relative" |
      cmp - "$packaged/Contents/$relative" ||
      { echo "ZIP and DMG differ at $relative" >&2; return 1; }
  done
}

# Check the actual shipping image, including after attachment on a case-insensitive volume.
verify_packaged_app() (
  local image="$1" source="$2" mount_dir packaged
  mount_dir="$(mktemp -d)"
  trap 'rmdir "$mount_dir"' EXIT
  hdiutil attach -readonly -nobrowse -noautoopen -mountpoint "$mount_dir" "$image"
  trap 'hdiutil detach "$mount_dir" && rmdir "$mount_dir"' EXIT
  packaged="$mount_dir/$(basename "$source")"
  python3 "$SCRIPT_DIR/resource-names.py" --check "$packaged"
  cmp "$source/Contents/MacOS/con" "$packaged/Contents/MacOS/con" || return 1
  verify_payload_pair "$3" "$packaged" || return 1
  codesign --verify --deep --strict --verbose=2 "$packaged"
  if [[ "${CON_REQUIRE_NOTARIZATION:-0}" == "1" ]]; then
    run_stapler validate "$packaged"
  fi
)

verify_native_binary_architecture() {
  local binary="$1" expected="$2" actual
  [[ -x "$binary" ]] || fail "missing native executable: $binary"
  actual="$(lipo -archs "$binary")" || fail "cannot read Mach-O architecture: $binary"
  [[ "$actual" == "$expected" ]] \
    || fail "native executable architecture mismatch: $binary (expected $expected, got $actual)"
}

# EX_NOHOST (68) includes transient ticket-service/network responses. Retry
# only that status; malformed, revoked, and invalid tickets remain fatal.
run_stapler() {
  local attempt=1
  local max_attempts=4
  local delay=10
  local status

  while true; do
    if xcrun stapler "$@"; then
      return 0
    else
      status=$?
    fi
    if [[ "$status" != "68" || "$attempt" -ge "$max_attempts" ]]; then
      return "$status"
    fi
    log "stapler failed with exit status $status; retrying in ${delay}s (${attempt}/${max_attempts})"
    sleep "$delay"
    delay=$((delay * 2))
    attempt=$((attempt + 1))
  done
}

decode_base64_to_file() {
  local output_path="$1"

  # Pre-create with restricted permissions to avoid exposing secrets
  # between write and chmod.
  install -m 600 /dev/null "$output_path"

  if printf 'TQ==' | base64 --decode >/dev/null 2>&1; then
    base64 --decode >"$output_path"
    return
  fi

  if printf 'TQ==' | base64 -D >/dev/null 2>&1; then
    base64 -D >"$output_path"
    return
  fi

  fail "base64 decoder with --decode or -D is required"
}

read_workspace_version() {
  awk -F'"' '
    /^\[workspace\.package\]$/ { in_workspace = 1; next }
    /^\[/ { in_workspace = 0 }
    in_workspace && /^version = / { print $2; exit }
  ' "$REPO_ROOT/Cargo.toml"
}

normalize_arch() {
  case "${1:-$(uname -m)}" in
    arm64|aarch64)
      printf 'arm64\n'
      ;;
    x86_64|amd64)
      printf 'x86_64\n'
      ;;
    *)
      fail "unsupported macOS architecture: ${1:-unknown}"
      ;;
  esac
}

default_rust_target() {
  case "$1" in
    arm64)
      printf 'aarch64-apple-darwin\n'
      ;;
    x86_64)
      printf 'x86_64-apple-darwin\n'
      ;;
    *)
      fail "unsupported architecture for Rust target: $1"
      ;;
  esac
}

derive_marketing_version() {
  local version="$1"
  printf '%s\n' "${version%%[-+]*}"
}

derive_build_number() {
  local build_number="${CON_BUILD_NUMBER:-}"

  if [[ -n "$build_number" ]]; then
    printf '%s\n' "$build_number"
    return
  fi

  # Use GITHUB_RUN_NUMBER when available — it is a monotonically increasing
  # integer scoped to the workflow, which gives Sparkle a reliable
  # "always-increasing" value for CFBundleVersion regardless of channel.
  if [[ -n "${GITHUB_RUN_NUMBER:-}" ]]; then
    printf '%s\n' "$GITHUB_RUN_NUMBER"
    return
  fi

  # Local fallback: 0.  Dev channel never polls for updates, so the
  # build number only appears in Finder "Get Info".  Using 0 ensures
  # any CI build (GITHUB_RUN_NUMBER >= 1) is always considered newer,
  # preventing the version-comparison trap where a local build's large
  # epoch timestamp makes CI releases look like downgrades.
  printf '0\n'
}

setup_release_env() {
  export CON_CHANNEL="${CON_CHANNEL:-stable}"
  case "$CON_CHANNEL" in
    stable|beta|dev)
      ;;
    *)
      fail "CON_CHANNEL must be 'stable', 'beta', or 'dev', got: $CON_CHANNEL"
      ;;
  esac

  export CON_ARCH="$(normalize_arch "${CON_ARCH:-}")"
  export CON_RUST_TARGET="${CON_RUST_TARGET:-$(default_rust_target "$CON_ARCH")}"
  export CON_APP_VERSION="${CON_APP_VERSION:-$(read_workspace_version)}"
  export CON_MARKETING_VERSION="${CON_MARKETING_VERSION:-$(derive_marketing_version "$CON_APP_VERSION")}"
  export CON_BUILD_NUMBER="$(derive_build_number)"
  export CON_BUNDLE_ID_BASE="${CON_BUNDLE_ID_BASE:-co.nowledge.con}"
  export CON_MINIMUM_SYSTEM_VERSION="${CON_MINIMUM_SYSTEM_VERSION:-10.15.7}"
  export CON_ICON_SOURCE="${CON_ICON_SOURCE:-$REPO_ROOT/assets/app-icons/con-raccoon-tail-A6.png}"
  export CON_DIST_ROOT="${CON_DIST_ROOT:-$REPO_ROOT/dist/macos/$CON_CHANNEL/$CON_ARCH}"

  local default_bundle_id="$CON_BUNDLE_ID_BASE"
  local default_app_name="con"
  if [[ "$CON_CHANNEL" == "beta" ]]; then
    default_bundle_id="${CON_BUNDLE_ID_BASE}.beta"
    default_app_name="con Beta"
  elif [[ "$CON_CHANNEL" == "dev" ]]; then
    default_bundle_id="${CON_BUNDLE_ID_BASE}.dev"
    default_app_name="con Dev"
  fi
  export CON_BUNDLE_ID="${CON_BUNDLE_ID:-$default_bundle_id}"
  export CON_APP_NAME="${CON_APP_NAME:-$default_app_name}"

  # Derive Sparkle feed URL from channel + arch if not explicitly set.
  # Dev builds never poll and must not inherit a public feed URL from
  # the caller's environment.
  # Pattern: https://con-releases.nowledge.co/appcast/{channel}-macos-{arch}.xml
  if [[ "$CON_CHANNEL" == "dev" ]]; then
    unset CON_SPARKLE_FEED_URL
  elif [[ -z "${CON_SPARKLE_FEED_URL:-}" && -n "${CON_SPARKLE_PUBLIC_ED_KEY:-}" ]]; then
    export CON_SPARKLE_FEED_URL="https://con-releases.nowledge.co/appcast/${CON_CHANNEL}-macos-${CON_ARCH}.xml"
  fi

  export CON_APP_BUNDLE_PATH="$CON_DIST_ROOT/$CON_APP_NAME.app"
  export CON_APP_ZIP_PATH="$CON_DIST_ROOT/${CON_APP_NAME// /-}-${CON_APP_VERSION}-macos-${CON_ARCH}.zip"
  export CON_DMG_PATH="$CON_DIST_ROOT/${CON_APP_NAME// /-}-${CON_APP_VERSION}-macos-${CON_ARCH}.dmg"
  export CON_CHECKSUM_PATH="$CON_DIST_ROOT/SHA256SUMS-macos-$CON_ARCH.txt"
}

signing_identity() {
  if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
    printf '%s\n' "$APPLE_SIGNING_IDENTITY"
    return
  fi

  if [[ "${CON_ALLOW_ADHOC_SIGNING:-0}" == "1" ]]; then
    printf '%s\n' '-'
    return
  fi

  fail "APPLE_SIGNING_IDENTITY is required unless CON_ALLOW_ADHOC_SIGNING=1"
}

have_notary_credentials() {
  if [[ -n "${APPLE_NOTARY_KEY_PATH:-}" && -n "${APPLE_NOTARY_KEY_ID:-}" && -n "${APPLE_NOTARY_ISSUER_ID:-}" ]]; then
    return 0
  fi

  if [[ -n "${APPLE_NOTARY_API_KEY_BASE64:-}" && -n "${APPLE_NOTARY_KEY_ID:-}" && -n "${APPLE_NOTARY_ISSUER_ID:-}" ]]; then
    return 0
  fi

  if [[ -n "${APPLE_ID:-}" && -n "${APPLE_APP_SPECIFIC_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]; then
    return 0
  fi

  return 1
}

prepare_notary_key_if_needed() {
  if [[ -n "${APPLE_NOTARY_KEY_PATH:-}" ]]; then
    if ! grep -q "BEGIN PRIVATE KEY" "$APPLE_NOTARY_KEY_PATH" 2>/dev/null; then
      fail "APPLE_NOTARY_KEY_PATH does not point to a valid .p8 private key"
    fi
    printf '%s\n' "$APPLE_NOTARY_KEY_PATH"
    return
  fi

  if [[ -z "${APPLE_NOTARY_API_KEY_BASE64:-}" ]]; then
    return
  fi

  local key_path="$CON_DIST_ROOT/AuthKey_${APPLE_NOTARY_KEY_ID}.p8"
  mkdir -p "$CON_DIST_ROOT"
  printf '%s' "$APPLE_NOTARY_API_KEY_BASE64" | decode_base64_to_file "$key_path"
  if ! grep -q "BEGIN PRIVATE KEY" "$key_path" 2>/dev/null; then
    rm -f "$key_path"
    fail "APPLE_NOTARY_API_KEY_BASE64 is present but does not decode to a valid .p8 private key"
  fi
  chmod 600 "$key_path"
  export APPLE_NOTARY_KEY_PATH="$key_path"
  printf '%s\n' "$key_path"
}

notarytool_submit() {
  local artifact="$1"
  require_cmd xcrun

  if [[ "${CON_SKIP_NOTARIZATION:-0}" == "1" ]]; then
    log "Skipping notarization for $artifact because CON_SKIP_NOTARIZATION=1"
    return
  fi

  if ! have_notary_credentials; then
    if [[ "${CON_REQUIRE_NOTARIZATION:-0}" == "1" ]]; then
      fail "notarization credentials are missing"
    fi
    log "Skipping notarization for $artifact because no credentials are configured"
    return
  fi

  local -a auth
  if [[ -n "${APPLE_NOTARY_KEY_ID:-}" && -n "${APPLE_NOTARY_ISSUER_ID:-}" ]]; then
    local key_path
    key_path="$(prepare_notary_key_if_needed)"
    auth=(--key "$key_path" --key-id "$APPLE_NOTARY_KEY_ID" --issuer "$APPLE_NOTARY_ISSUER_ID")
  else
    auth=(--apple-id "$APPLE_ID" --password "$APPLE_APP_SPECIFIC_PASSWORD" --team-id "$APPLE_TEAM_ID")
  fi

  # notarytool can exit successfully with an Invalid submission.
  local result status submission
  log "Submitting $artifact for notarization"
  result="$(xcrun notarytool submit "$artifact" "${auth[@]}" --wait --output-format json)" || return 1
  submission="$(plutil -extract id raw -o - - <<<"$result")" || return 1
  status="$(plutil -extract status raw -o - - <<<"$result")" || return 1
  log "Notarization $submission: $status"
  if [[ "$status" != Accepted ]]; then
    xcrun notarytool log "$submission" "${auth[@]}" | plutil -extract issues json -o - - || true
    return 1
  fi
}

generate_info_plist() {
  local plist_path="$1"
  local sparkle_keys=""

  if [[ -n "${CON_SPARKLE_FEED_URL:-}" ]]; then
    sparkle_keys+="  <key>SUFeedURL</key>\n  <string>${CON_SPARKLE_FEED_URL}</string>\n"
  fi

  if [[ -n "${CON_SPARKLE_PUBLIC_ED_KEY:-}" ]]; then
    sparkle_keys+="  <key>SUPublicEDKey</key>\n  <string>${CON_SPARKLE_PUBLIC_ED_KEY}</string>\n"
  fi

  if [[ -n "$sparkle_keys" ]]; then
    sparkle_keys+="  <key>SUEnableAutomaticChecks</key>\n  <true/>\n"
    # Installation always needs an explicit decision, including for users with
    # an older SUAutomaticallyUpdate preference in NSUserDefaults.
    sparkle_keys+="  <key>SUAllowsAutomaticUpdates</key>\n  <false/>\n"
    sparkle_keys+="  <key>SUAutomaticallyUpdate</key>\n  <false/>\n"
  fi

  cat >"$plist_path" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>${CON_APP_NAME}</string>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key>
      <string>Folder</string>
      <key>CFBundleTypeRole</key>
      <string>Shell</string>
      <key>LSItemContentTypes</key>
      <array>
        <string>public.folder</string>
      </array>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
    </dict>
  </array>
  <key>CFBundleExecutable</key>
  <string>con</string>
  <key>CFBundleIconFile</key>
  <string>con.icns</string>
  <key>CFBundleIdentifier</key>
  <string>${CON_BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${CON_APP_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${CON_MARKETING_VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${CON_BUILD_NUMBER}</string>
  <key>LSMinimumSystemVersion</key>
  <string>${CON_MINIMUM_SYSTEM_VERSION}</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSPrincipalClass</key>
  <string>NSApplication</string>
  <key>ConReleaseChannel</key>
  <string>${CON_CHANNEL}</string>
$(printf '%b' "$sparkle_keys")
</dict>
</plist>
EOF
}

package_dmg() {
  local staging_dir
  staging_dir="$(mktemp -d "$CON_DIST_ROOT/dmg.XXXXXX")"

  ditto "$CON_APP_BUNDLE_PATH" "$staging_dir/$(basename "$CON_APP_BUNDLE_PATH")"
  ln -s /Applications "$staging_dir/Applications"

  rm -f "$CON_DMG_PATH"
  # Preserve the exact resource names sealed at signing.
  hdiutil create \
    -volname "$CON_APP_NAME" \
    -srcfolder "$staging_dir" \
    -fs APFS \
    -format UDZO \
    -ov \
    "$CON_DMG_PATH"

  rm -rf "$staging_dir"
}
