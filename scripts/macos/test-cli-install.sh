#!/usr/bin/env bash
# Exercise the shipping macOS link step without mounting a DMG or opening con.
set -euo pipefail
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
export HOME="$root/test home"
link="$HOME/.local/bin/con-cli"
export PATH="$HOME/.local/bin:/usr/bin:/bin"
sed -n '/^  cli_src=/,/^  # Launch/p' scripts/install.sh > "$root/link.sh"
install_cli() {
  install_dir=$root cli_choice=${3:-}
  target="$root/$1.app"
  mkdir -p "$target/Contents/MacOS"
  printf '#!/bin/sh\necho "%s"\n' "$1" > "$target/Contents/MacOS/con-cli"
  chmod +x "$target/Contents/MacOS/con-cli"
  (
    pass() { echo "$*"; }
    fail() { echo "$*" >&2; exit 1; }
    B='' DIM='' R=''
    source "$root/link.sh"
    [[ "$cli_installed" == "$2" ]]
  ) > "$root/report"
}
install_cli 'con Beta' 1
install_cli 'con Beta' 1
install_cli con 0
[[ "$(readlink "$link")" == "$root/con Beta.app/Contents/MacOS/con-cli" ]]
grep -Fq "con-cli on PATH  $link" "$root/report"
# Execute the actual link step from a separate installer process. Keep a
# warmed shell alive while separately checking a fresh shell at each step.
cat >"$root/select" <<'SH'
set -eu
install_dir=$1 target="$1/$2.app" cli_choice=$3
pass() { :; }
fail() { exit 1; }
B='' DIM='' R=''
. "$1/link.sh"
test "$cli_installed" = 1
SH
for shell in /bin/bash /bin/zsh; do
  "$shell" -f -c '
    set -eu
    verify() {
      con-cli > "$root/version"
      test "$(cat "$root/version")" = "$1"
      test "$("$shell" -f -c con-cli)" = "$1"
    }
    root=$1 link=$2 shell=$3
    verify "con Beta"
    /bin/sh "$root/select" "$root" con stable
    verify con
    /bin/sh "$root/select" "$root" "con Beta" beta
    verify "con Beta"
  ' _ "$root" "$link" "$shell"
done
# A package manager can precede the user link. Never execute its CLI.
mkdir -p "$root/brew/bin"
printf '#!/bin/sh\ntouch "$HOME/unexpected"\n' > "$root/brew/bin/con-cli"
chmod +x "$root/brew/bin/con-cli"
PATH="$root/brew/bin:$PATH" install_cli con 0 stable
[[ "$(readlink "$link")" == "$root/con Beta.app/Contents/MacOS/con-cli" ]]
PATH="$root/brew/bin:$PATH" install_cli 'con Beta' 1
grep -Fq "con-cli on PATH  $root/brew/bin/con-cli" "$root/report"
grep -Fq "bundled CLI  $root/con Beta.app/Contents/MacOS/con-cli" "$root/report"
[[ ! -e "$HOME/unexpected" ]]
install_cli 'con Beta' 1
if grep -q 'con-cli on PATH' "$root/report"; then exit 1; fi
rm "$link"
ln -s nonexistent "$link"
install_cli con 0 stable
[[ "$(readlink "$link")" == nonexistent ]]
rm "$link"
echo wrapper > "$link"
install_cli con 0 stable
[[ "$(cat "$link")" == wrapper ]]
rm "$link"
mkdir "$link"
install_cli con 0 stable
[[ ! -e "$link/con-cli" ]]
