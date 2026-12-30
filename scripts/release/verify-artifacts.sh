#!/usr/bin/env bash
#
# Release artifact shape checks.
#
# These checks run inside the platform release workflows before artifacts are
# uploaded. They are intentionally boring and strict: a release artifact that
# cannot expose `con-cli` must fail before it can reach GitHub Releases or an
# updater appcast.

set -euo pipefail

fail() {
  printf '[release-verify] ERROR: %s\n' "$*" >&2
  exit 1
}

log() {
  printf '[release-verify] %s\n' "$*"
}

verify_cli() {
  local cli="$1" expected="$2" actual
  "$cli" --help >/dev/null
  actual="$("$cli" --version)" || fail "$cli --version failed"
  [[ "$actual" == "con-cli $expected" ]] \
    || fail "expected con-cli $expected, got $actual in $cli"
}

require_file() {
  local path="$1"
  [[ -f "$path" ]] || fail "missing file: $path"
}

require_executable() {
  local path="$1"
  [[ -x "$path" ]] || fail "missing executable: $path"
}

require_symlink_target() {
  local path="$1"
  local expected_target="$2"
  [[ -L "$path" ]] || fail "missing symlink: $path"
  [[ "$(readlink "$path")" == "$expected_target" ]] \
    || fail "$path must point to $expected_target"
}

require_desktop_entry() {
  local desktop="$1"
  local entry="$2"
  grep -Fqx "$entry" "$desktop" \
    || fail "$(basename "$desktop") is missing desktop entry: $entry"
}

verify_terminal_desktop_contract() {
  local desktop="$1"
  require_file "$desktop"
  require_desktop_entry "$desktop" "X-TerminalArgExec=-e"
  require_desktop_entry "$desktop" "X-TerminalArgDir=--working-directory="
  require_desktop_entry "$desktop" "X-TerminalArgTitle=--title="
  require_desktop_entry "$desktop" "X-TerminalArgAppId=--app-id="
}

verify_macos_app_contract() {
  local app="$1"
  require_executable "$app/Contents/MacOS/con"
  require_executable "$app/Contents/MacOS/con-cli"
  require_symlink_target "$app/Contents/MacOS/ghostty" con-cli
  verify_cli "$app/Contents/MacOS/con-cli" "${CON_APP_VERSION:?missing macOS release version}"
}

verify_linux() (
  local tarball="$1"
  local checksum="$2"

  require_file "$tarball"
  require_file "$checksum"

  local tarball_name
  tarball_name="$(basename "$tarball")"

  log "checking Linux checksum"
  (
    cd "$(dirname "$checksum")"
    if command -v sha256sum >/dev/null 2>&1; then
      sha256sum -c "$(basename "$checksum")"
    else
      shasum -a 256 -c "$(basename "$checksum")"
    fi
  )

  log "checking Linux tarball layout"
  tar -tzf "$tarball" | grep -E "/con$" >/dev/null \
    || fail "$tarball_name does not contain con"
  tar -tzf "$tarball" | grep -E "/con-cli$" >/dev/null \
    || fail "$tarball_name does not contain con-cli"
  tar -tzf "$tarball" | grep -E "/co\\.nowledge\\.con\\.desktop$" >/dev/null \
    || fail "$tarball_name does not contain co.nowledge.con.desktop"
  tar -tzf "$tarball" | grep -E "/co\\.nowledge\\.con\\.png$" >/dev/null \
    || fail "$tarball_name does not contain co.nowledge.con.png"

  local tmp
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT

  tar -xzf "$tarball" -C "$tmp"
  local root_count
  root_count="$(find "$tmp" -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d '[:space:]')"
  [[ "$root_count" == "1" ]] \
    || fail "$tarball_name must extract to exactly one top-level directory, found $root_count"

  local root
  root="$(find "$tmp" -mindepth 1 -maxdepth 1 -type d -print -quit)"
  [[ -n "$root" ]] || fail "$tarball_name did not extract to a top-level directory"

  require_executable "$root/con"
  require_executable "$root/con-cli"
  require_file "$root/co.nowledge.con.desktop"
  require_file "$root/co.nowledge.con.png"
  require_desktop_entry "$root/co.nowledge.con.desktop" "TryExec=con"
  require_desktop_entry "$root/co.nowledge.con.desktop" "Icon=co.nowledge.con"
  verify_terminal_desktop_contract "$root/co.nowledge.con.desktop"
  verify_cli "$root/con-cli" "${CON_RELEASE_VERSION:?missing Linux release version}"
  log "Linux artifact OK: $tarball_name"
)

# Scope the EXIT trap to this verification, including failed bundle checks.
verify_macos() (
  local app="$1"
  local zip="$2"
  local dmg="$3"
  local checksum="$4"

  [[ -d "$app" ]] || fail "missing app bundle: $app"
  require_file "$zip"
  require_file "$dmg"
  require_file "$checksum"

  verify_macos_app_contract "$app"

  log "checking macOS checksum"
  (
    cd "$(dirname "$checksum")"
    shasum -a 256 -c "$(basename "$checksum")"
  )

  log "checking macOS ZIP layout"
  local zip_root mount_point="" mounted=false
  zip_root="$(mktemp -d)"
  trap '
    rm -rf "$zip_root"
    if [[ -n "$mount_point" ]]; then
      if [[ "$mounted" == true ]]; then
        hdiutil detach -quiet "$mount_point" ||
          hdiutil detach -force -quiet "$mount_point" ||
          fail "could not detach verification image at $mount_point"
      fi
      rmdir "$mount_point"
    fi
  ' EXIT
  unzip -q "$zip" -d "$zip_root"
  local zip_app=""
  for candidate in "$zip_root"/*.app; do
    if [[ -d "$candidate" ]]; then
      zip_app="$candidate"
      break
    fi
  done
  [[ -n "$zip_app" ]] || fail "$(basename "$zip") does not contain an app bundle"
  verify_macos_app_contract "$zip_app"

  log "checking macOS DMG layout"
  mount_point="$(mktemp -d)"
  hdiutil attach -quiet -readonly -nobrowse -mountpoint "$mount_point" "$dmg"
  mounted=true

  local mounted_app=""
  for candidate in "$mount_point"/*.app; do
    if [[ -d "$candidate" ]]; then
      mounted_app="$candidate"
      break
    fi
  done
  [[ -n "$mounted_app" ]] || fail "$(basename "$dmg") does not contain an app bundle"
  verify_macos_app_contract "$mounted_app"

  log "macOS artifact OK: $(basename "$dmg")"
)

case "${1:-}" in
  desktop)
    [[ "$#" -eq 2 ]] || fail "usage: $0 desktop <desktop-entry>"
    verify_terminal_desktop_contract "$2"
    log "terminal desktop contract OK: $(basename "$2")"
    ;;
  linux)
    [[ "$#" -eq 3 ]] || fail "usage: $0 linux <tarball> <checksum>"
    verify_linux "$2" "$3"
    ;;
  macos)
    [[ "$#" -eq 5 ]] || fail "usage: $0 macos <app> <zip> <dmg> <checksum>"
    verify_macos "$2" "$3" "$4" "$5"
    ;;
  *)
    fail "usage: $0 {desktop|linux|macos} ..."
    ;;
esac
