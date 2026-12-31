#!/bin/bash
# Exercise the piped installer without networking, real app launches or /Applications.
set -euo pipefail
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
export HOME="$root/home with spaces" TMPDIR="$root/tmp" FIX="$root"
mkdir -p "$HOME/.local/bin" "$root/bin" "$TMPDIR" "$root/Applications" "$root/pkg"
export PATH="$root/bin:/usr/bin:/bin"
unset CON_INSTALL_VERSION CON_INSTALL_CLI
sed 's|install_dir="/Applications"|install_dir="$FIX/Applications"|' scripts/install.sh > "$root/install"
grep -Fq 'install_dir="$FIX/Applications"' "$root/install"
cat >"$root/bin/uname" <<'SH'
#!/bin/sh
case "$1" in -s) echo "$SYSTEM";; -m) echo x86_64;; esac
SH
cat >"$root/bin/curl" <<'SH'
#!/bin/sh
set -eu
case "$2" in
  */releases/latest|*/releases/tags/v*)
    echo "$2" >> "$FIX/requests"
    case "$MODE" in
      compact) printf '%s\n' '{"extra":{"tag_name":"v8.8.8"},"body":"\"tag_name\": \"v2.0.0\"","id":1,"tag_name":"v0.1.0-beta.254","name":"v9.9.9","assets":[]}';;
      conflict-tag) echo '{"tag_name":"v1.0.0","tag_name":"v0.1.0-beta.254"}';;
      no-tag) echo '{"metadata":{"tag_name":"v1.0.0"},"name":"v0.1.0-beta.254"}';;
      *) printf '{\n  "tag_name": "v0.1.0-beta.254",\n  "name": "Beta"\n}\n';;
    esac;;
  */v0.1.0-beta.254/SHA256SUMS-*.txt)
    hash=$(shasum -a 256 < "$FIX/archive")
    line="${hash%% *}  $NAME"
    case "$MODE" in
      missing) exit 1;;
      duplicate) printf '%s\n%s\n' "$line" "$line";;
      bad) echo "abc  $NAME";;
      suffix) echo "$line.bak";;
      mismatch) printf '%064d  %s\n' 0 "$NAME";;
      *) printf '%s\r\n' "$line";;
    esac > "$4";;
  */v0.1.0-beta.254/"$NAME") cp "$FIX/archive" "$4";;
  *) exit 1;;
esac
SH
cat >"$root/bin/mv" <<'SH'
#!/bin/sh
case "$MODE:$*" in
  fail:*".con-install/con-cli "*) exit 1;;
  fail:*".app.install/new.app "*) exit 1;;
  vanished:*".app.install/new.app "*) /bin/mv "$1" "$FIX/vanished.app"; exit 1;;
  conflict:*".app.install/new.app "*) mkdir "$2"; echo other > "$2/foreign"; exit 1;;
  incomplete:*".app.install/new.app "*) /bin/mv "$1" "$2"; rm "$2/Contents/MacOS/con-cli"; exit 0;;
esac
exec /bin/mv "$@"
SH
cat >"$root/bin/hdiutil" <<'SH'
#!/bin/sh
if [ "$1" = attach ]; then cp -R "$FIX/con Beta.app" "$5/"; fi
SH
cat >"$root/bin/codesign" <<'SH'
#!/bin/sh
case "$*" in *JMU55RJW2K*co.nowledge.con.beta*) test "$MODE" != unsigned;; *) exit 1;; esac
SH
cat >"$root/bin/ditto" <<'SH'
#!/bin/sh
cp -R "$1" "$2"
SH
for tool in open gtk-update-icon-cache update-desktop-database; do
  printf '#!/bin/sh\nexit 0\n' > "$root/bin/$tool"
done
if ! command -v flock >/dev/null; then
  printf '#!/bin/sh\nexit 0\n' > "$root/bin/flock"
fi
chmod +x "$root/bin/"*
run() {
  export MODE="$1"
  if sh < "$root/install" > "$root/report" 2>&1; then
    [[ "$2" == ok ]] || { cat "$root/report"; exit 1; }
  else
    grep -Fq "$2" "$root/report" || { cat "$root/report"; exit 1; }
  fi
  [[ -z "$(ls -A "$TMPDIR")" ]]
}
export SYSTEM=Linux NAME=con-0.1.0-beta.254-linux-x86_64.tar.gz
bin="$HOME/.local/bin"
for file in con con-cli; do
  echo old > "$bin/$file"
  echo new > "$root/pkg/$file"
done
tar czf "$root/archive" -C "$root" pkg
CON_INSTALL_VERSION=v1.0.0-rc.1 run normal 'invalid CON_INSTALL_VERSION'
CON_INSTALL_VERSION=bad run normal 'invalid CON_INSTALL_VERSION'
CON_INSTALL_VERSION=1.0.0 run normal 'does not match'
run no-tag 'could not determine release'
run conflict-tag 'unsupported release tag'
run missing 'could not download'
for bad in bad mismatch duplicate suffix; do run "$bad" checksum; done
run fail 'could not install con-cli'
for file in con con-cli; do [[ $(cat "$bin/$file") == old ]]; done
if [[ $(/usr/bin/uname -s) == Linux ]]; then
  (exec 8>>"$bin/.con-update.lock"; flock -s 8; run normal 'close con')
fi
rm "$bin/con-cli"
ln -s other-cli "$bin/con-cli"
run normal 'managed elsewhere'
[[ -L "$bin/con-cli" ]]
rm "$bin/con-cli"
run compact ok
CON_INSTALL_VERSION=v0.1.0-beta.254 run compact ok
grep -q '/tags/v0.1.0-beta.254$' "$root/requests"
for file in con con-cli; do [[ $(cat "$bin/$file") == new ]]; done
rm "$root/pkg/con-cli"
tar czf "$root/archive" -C "$root" pkg
run normal 'invalid con-cli'
export SYSTEM=Darwin NAME=con-Beta-0.1.0-beta.254-macos-x86_64.dmg
app="$root/Applications/con Beta.app"
for file in con con-cli; do
  for dir in "$app" "$root/con Beta.app"; do
    mkdir -p "$dir/Contents/MacOS"
    echo old > "$dir/Contents/MacOS/$file"
    chmod +x "$dir/Contents/MacOS/$file"
  done
  echo new > "$root/con Beta.app/Contents/MacOS/$file"
done
CON_INSTALL_CLI=beta run normal 'requires CON_INSTALL_VERSION'
CON_INSTALL_CLI=stable CON_INSTALL_VERSION=0.1.0-beta.254 run normal 'must match'
export HOMEBREW_PREFIX="$root/brew prefix"
receipt="$HOMEBREW_PREFIX/Caskroom/con-beta/0.1.0-beta.253/con Beta.app"
mkdir -p "$(dirname "$receipt")"
ln -s "$app" "$receipt"
# Missing checksums would fail if the download had been attempted.
CON_INSTALL_VERSION=0.1.0-beta.254 CON_INSTALL_CLI=beta run missing 'brew upgrade --cask --greedy nowledge-co/tap/con-beta'
[[ $(cat "$app/Contents/MacOS/con") == old ]]
mv "$app" "$root/other.app"
run missing 'Homebrew manages'
mv "$root/other.app" "$app"
rm "$receipt"
ln -s "$root/con Beta.app" "$receipt"
# A separate appdir is independent, even when the token is the same.
run unsigned 'unexpected or incomplete'
run fail 'could not install con Beta.app'
[[ $(cat "$app/Contents/MacOS/con") == old ]]
run vanished 'could not install con Beta.app'
for file in con con-cli; do [[ $(cat "$app/Contents/MacOS/$file") == old ]]; done
swap="$root/Applications/.con Beta.app.install"
for mode in conflict incomplete; do
  run "$mode" 'Previous app retained'
  [[ $(cat "$swap/previous.app/Contents/MacOS/con-cli") == old ]]
  if [[ $mode == conflict ]]; then [[ $(cat "$app/foreign") == other ]]; fi
  rm -rf "$app"
  mv "$swap/previous.app" "$app"
  rm -rf "$swap"
done
run normal ok
[[ ! -e "$swap" ]]
[[ $(cat "$app/Contents/MacOS/con-cli") == new ]]
echo "PASS installer resolution, integrity and rollback"
