#!/usr/bin/env bash
# Exercise the shipping macOS link step without mounting a DMG or opening con.
set -euo pipefail
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
export HOME="$root/test home"
link="$HOME/.local/bin/con-cli"
export PATH="$HOME/.local/bin:$PATH"
sed -n '/^  cli_src=/,/^  # Launch/p' scripts/install.sh > "$root/link.sh"
install_cli() {
  target="$root/$1.app"
  mkdir -p "$target/Contents/MacOS"
  cp /usr/bin/true "$target/Contents/MacOS/con-cli"
  (
    pass() { :; }
    fail() { echo "$*" >&2; exit 1; }
    B='' DIM='' R=''
    source "$root/link.sh"
    [[ "$cli_installed" == "$2" ]]
  )
}
install_cli 'con Beta' 1
install_cli 'con Beta' 1
install_cli con 0
[[ "$(readlink "$link")" == "$root/con Beta.app/Contents/MacOS/con-cli" ]]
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
