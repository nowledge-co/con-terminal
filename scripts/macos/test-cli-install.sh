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
# Model a confirmed change of the direct link, then a rollback. Keep a
# warmed shell alive while separately checking a fresh shell at each step.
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
    ln -sfn "$root/con.app/Contents/MacOS/con-cli" "$link"
    verify con
    ln -sfn "$root/con Beta.app/Contents/MacOS/con-cli" "$link"
    verify "con Beta"
  ' _ "$root" "$link" "$shell"
done
# A package manager can precede the user link. Never execute its CLI.
mkdir -p "$root/brew/bin"
printf '#!/bin/sh\ntouch "$HOME/unexpected"\n' > "$root/brew/bin/con-cli"
chmod +x "$root/brew/bin/con-cli"
PATH="$root/brew/bin:$PATH" install_cli 'con Beta' 1
grep -Fq "con-cli on PATH  $root/brew/bin/con-cli" "$root/report"
grep -Fq "bundled CLI  $root/con Beta.app/Contents/MacOS/con-cli" "$root/report"
[[ ! -e "$HOME/unexpected" ]]
install_cli 'con Beta' 1
if grep -q 'con-cli on PATH' "$root/report"; then exit 1; fi
rm "$link"
ln -s nonexistent "$link"
install_cli con 0
[[ "$(readlink "$link")" == nonexistent ]]
rm "$link"
echo wrapper > "$link"
install_cli con 0
[[ "$(cat "$link")" == wrapper ]]
rm "$link"
mkdir "$link"
install_cli con 0
[[ ! -e "$link/con-cli" ]]
