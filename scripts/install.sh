#!/bin/sh
# con — Unix terminal emulator installer (macOS + Linux).
# Usage: curl -fsSL https://con-releases.nowledge.co/install.sh | sh
#
# macOS path: download the signed DMG, mount it, copy the bundled
#   `con*.app` into /Applications, expose the bundled `con-cli`
#   from ~/.local/bin, then launch it. Same app flow that's been
#   live since the macOS DMG release pipeline shipped.
# Linux path: download the channel tarball, extract `con` and `con-cli` into
#   ~/.local/bin, drop a `.desktop` entry into ~/.local/share/applications
#   so it shows up in your launcher, and `chmod +x` the binary. The
#   binary is self-contained — no shared libs other than the GPUI Linux
#   runtime apt deps that come pre-installed on every modern desktop
#   distro.
#
# Both paths share the same one-liner UX: pretty banner, channel
# detection from the GitHub `releases/latest` tag, no sudo unless the
# install dir actually requires it. In-app updates use signed appcasts
# independently of this first-install script.

set -eu

REPO="nowledge-co/con-terminal"

# ── Colors ──────────────────────────────────────────────────────────────────

ESC=$(printf '\033')

if [ -t 1 ]; then
  R="${ESC}[0m"  B="${ESC}[1m"
  OK="${ESC}[38;2;0;210;160m"
  DIM="${ESC}[38;2;140;150;175m"
  ERR="${ESC}[38;2;230;57;70m"
else
  R=""  B=""  OK=""  DIM=""  ERR=""
fi

pass() { printf "   ${OK}✓${R}  %s\n" "$*"; }
fail() { printf "   ${ERR}✗${R}  %s\n" "$*" >&2; exit 1; }

# ── Banner ──────────────────────────────────────────────────────────────────
# Exact output from: npx oh-my-logo "con" --palette-colors "#4ea8ff,#a855f7,#ec4899" --filled --block-font tiny --color

print_banner() {
  printf "\n"
  if [ -t 1 ]; then
    printf '   \033[38;5;111m█▀\033[38;5;105m▀\033[38;5;141m █▀\033[38;5;177m█\033[38;5;176m █\033[38;5;170m▄\033[38;5;169m \033[38;5;205m█\033[0m\n'
    printf '   \033[38;5;111m█▄\033[38;5;105m▄\033[38;5;141m █▄\033[38;5;177m█\033[38;5;176m █\033[38;5;170m \033[38;5;169m▀\033[38;5;205m█\033[0m\n'
  else
    printf '   con\n'
  fi
  printf "\n"
}

print_banner

# ── Preflight ───────────────────────────────────────────────────────────────

uname_s="$(uname -s)"
case "$uname_s" in
  Darwin) os="macos" ;;
  Linux)  os="linux" ;;
  *)      fail "unsupported OS: $uname_s (con supports macOS and Linux via this script; Windows uses install.ps1)" ;;
esac

arch="$(uname -m)"
case "$arch" in
  arm64|aarch64) art_arch="arm64"  ;;
  x86_64|amd64)  art_arch="x86_64" ;;
  *)             fail "unsupported architecture: $arch" ;;
esac

# ── Resolve ─────────────────────────────────────────────────────────────────
#
# Explicit pins never fall back to Latest. Keep the URL relative to this repo.
valid_version() {
  case "$1" in ''|*[!0-9a-z.-]*) return 1 ;; esac
  printf '%s\n' "$1" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-(beta|dev)\.[0-9]+)?$'
}
install_version="${CON_INSTALL_VERSION:-}"
if [ -n "$install_version" ]; then
  install_version="${install_version#v}"
  valid_version "$install_version" || fail "invalid CON_INSTALL_VERSION"
fi

if [ -n "$install_version" ]; then
  release_api="https://api.github.com/repos/${REPO}/releases/tags/v${install_version}"
else
  release_api="https://api.github.com/repos/${REPO}/releases/latest"
fi

release_json="$(curl -fsSL "$release_api" 2>/dev/null)" \
  || fail "could not reach GitHub"

# GitHub may return a single line. Read only top-level tag_name strings,
# ignoring nested metadata and escaped quotes in release notes.
tag="$(printf '%s\n' "$release_json" | LC_ALL=C awk '
  {
    line = $0
    while (match(line, /"([^"\\]|\\.)*"|[][{}:,]/)) {
      token = substr(line, RSTART, RLENGTH)
      line = substr(line, RSTART + RLENGTH)
      if (depth == 1 && token == "\"tag_name\"" && (previous == "{" || previous == ",")) {
        count++
        pending = 1
      } else if (pending == 1 && token == ":") {
        pending = 2
      } else if (pending) {
        if (pending == 2 && substr(token, 1, 1) == "\"")
          tag = substr(token, 2, length(token) - 2)
        pending = 0
      }
      previous = token
      if (token == "{" || token == "[") depth++
      if (token == "}" || token == "]") depth--
    }
  }
  END { if (count > 1) print "ambiguous"; else print tag }
')"
[ -n "$tag" ] || fail "could not determine release${install_version:+ for v${install_version}}"
version="${tag#v}"
valid_version "$version" && [ "$tag" = "v$version" ] || fail "unsupported release tag"
[ -z "$install_version" ] || [ "$install_version" = "$version" ] || fail "release does not match the requested version"

channel=""
case "$version" in
  *-beta.*)  channel="Beta" ;;
  *-dev.*)   channel="Dev" ;;
esac

# Only a pinned direct macOS install can explicitly change CLI ownership.
cli_choice="${CON_INSTALL_CLI:-}"
if [ -n "$cli_choice" ]; then
  [ -n "$install_version" ] || fail "CON_INSTALL_CLI requires CON_INSTALL_VERSION"
  case "$os:$channel:$cli_choice" in
    macos:Beta:beta|macos::stable) ;;
    *) fail "CON_INSTALL_CLI must match a pinned macOS beta or stable release" ;;
  esac
fi

# Homebrew moves the app and leaves a symlink in its versioned Caskroom.
# Match the destination, not just the token or the first CLI on PATH.
check_cask_owner() {
  case "$channel" in
    Beta) token=con-beta ;;
    '') token=con ;;
    *) return 0 ;;
  esac
  for prefix in "${HOMEBREW_PREFIX:-}" /opt/homebrew /usr/local; do
    [ -n "$prefix" ] || continue
    for receipt in "$prefix/Caskroom/$token"/*/"$app_name"; do
      [ -L "$receipt" ] || continue
      if [ "$receipt" -ef "$target" ] || [ "$(readlink "$receipt")" = "$target" ]; then
        fail "Homebrew manages $app_name. Run brew upgrade --cask --greedy nowledge-co/tap/$token"
      fi
    done
  done
}

base_url="https://github.com/$REPO/releases/download/$tag"
if [ "$os" = macos ]; then
  install_dir="/Applications"
  app_name="con${channel:+ $channel}.app"
  target="$install_dir/$app_name"
  check_cask_owner
  asset="con${channel:+-$channel}-$version-macos-$art_arch.dmg"
  sums="SHA256SUMS-macos-$art_arch.txt"
else
  asset="con-$version-linux-$art_arch.tar.gz"
  sums="SHA256SUMS-linux.txt"
fi
asset_url="$base_url/$asset"

if [ -n "$channel" ]; then
  pass "${B}con ${channel}${R}  ${DIM}${version} · ${os} · ${art_arch}${R}"
else
  pass "${B}con${R}  ${DIM}${version} · ${os} · ${art_arch}${R}"
fi

# ── Download ────────────────────────────────────────────────────────────────

tmpdir="$(mktemp -d)"
mount_point=""
cleanup() {
  if [ -n "$mount_point" ]; then
    hdiutil detach -quiet "$mount_point" 2>/dev/null || return
  fi
  rm -rf "$tmpdir"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

if [ "$os" = "macos" ]; then
  archive_path="${tmpdir}/con.dmg"
else
  archive_path="${tmpdir}/con.tar.gz"
fi

printf "   ${DIM}·${R}  downloading"
curl -fSL "$asset_url" -o "$archive_path" 2>/dev/null \
  || fail "download failed"
curl -fsSL "$base_url/$sums" -o "$tmpdir/sums" || fail "could not download $sums"
expected=$(awk -v name="$asset" '
  { sub(/\r$/, "") }
  $2 == name {
    count++
    if (NF != 2 || length($1) != 64 || $1 ~ /[^0-9a-fA-F]/) exit 1
    hash = tolower($1)
  }
  END { if (count != 1) exit 1; print hash }
' "$tmpdir/sums") || fail "missing or invalid checksum for $asset"
if command -v sha256sum >/dev/null 2>&1; then
  digest=$(sha256sum < "$archive_path") || fail "could not verify download"
else
  digest=$(shasum -a 256 < "$archive_path") || fail "could not verify download"
fi
[ "$expected" = "${digest%% *}" ] || fail "checksum mismatch for $asset"
size="$(du -h "$archive_path" | cut -f1 | tr -d ' ')"
printf "\r\033[K"
pass "downloaded  ${DIM}${size}${R}"

# ── Install ─────────────────────────────────────────────────────────────────

if [ "$os" = "macos" ]; then
  printf "   ${DIM}·${R}  installing"

  mkdir -p "$tmpdir/con-volume"
  hdiutil attach -quiet -nobrowse -mountpoint "$tmpdir/con-volume" "$archive_path" \
    || fail "could not mount disk image"
  mount_point="$tmpdir/con-volume"

  app_src="$mount_point/$app_name"
  bundle_id=co.nowledge.con
  case "$channel" in
    Beta) bundle_id=co.nowledge.con.beta ;;
    Dev) bundle_id=co.nowledge.con.dev ;;
  esac
  verify_bundle() {
    [ -x "$1/Contents/MacOS/con" ] && [ -x "$1/Contents/MacOS/con-cli" ] &&
      codesign --verify --deep --strict "-R=anchor apple generic and certificate leaf[subject.OU] = JMU55RJW2K and identifier \"$bundle_id\"" "$1"
  }
  check_cask_owner
  verify_bundle "$app_src" || fail "unexpected or incomplete $app_name"
  [ ! -L "$target" ] || fail "existing app is a symlink. Use its original installer."
  if [ -e "$target" ]; then
    verify_bundle "$target" || fail "existing app has a different identity. Move it aside first."
  fi
  # Copy and verify on the destination volume before moving the live app.
  install_cmd() {
    if [ -w "$install_dir" ]; then "$@"; else sudo "$@"; fi
  }
  swap="$install_dir/.$app_name.install"
  install_cmd mkdir -m 755 "$swap" || fail "check for an unfinished installation at $swap"
  # A missing staging directory is not proof that the new app was installed.
  # Keep the backup until the destination has passed its own identity check.
  committed=0
  finish_swap() {
    if [ "$committed" = 0 ] && [ -d "$swap/previous.app" ]; then
      if [ -e "$target" ] || [ -L "$target" ]; then echo "Previous app retained at $swap" >&2; return; fi
      install_cmd mv "$swap/previous.app" "$target" || { echo "Previous app retained at $swap" >&2; return; }
    fi
    install_cmd rm -rf "$swap"
  }
  trap 'finish_swap; cleanup' EXIT
  install_cmd ditto "$app_src" "$swap/new.app" || fail "could not stage $app_name"
  verify_bundle "$swap/new.app" || fail "copied app did not pass verification"
  hdiutil detach -quiet "$mount_point"
  mount_point=""
  if [ -d "$target" ]; then
    install_cmd mv "$target" "$swap/previous.app" || fail "could not move existing app"
  fi
  if [ -e "$target" ] || [ -L "$target" ]; then fail "destination changed during installation"; fi
  install_cmd mv "$swap/new.app" "$target" || fail "could not install $app_name"
  [ ! -L "$target" ] && verify_bundle "$target" || fail "installed app did not pass verification"
  committed=1
  trap cleanup EXIT
  finish_swap

  printf "\r\033[K"
  pass "installed  ${DIM}${install_dir}/${app_name}${R}"

  cli_src="${target}/Contents/MacOS/con-cli"
  cli_installed=0
  switch_direct_cli() (
    [ -n "$cli_choice" ] && [ -L "$cli_link" ] || exit 1
    previous=$(readlink "$cli_link") || exit 1
    case "$cli_choice:$previous" in
      "stable:$install_dir/con Beta.app/Contents/MacOS/con-cli"|"beta:$install_dir/con.app/Contents/MacOS/con-cli") ;;
      *) exit 1 ;;
    esac
    # Do not change a shadowed link when another installer owns PATH.
    active=$(command -v con-cli 2>/dev/null || true)
    [ "$active" = "$cli_link" ] || exit 1
    scratch=$(mktemp -d "$bin_dir/.con-link.XXXXXXXX") || exit 1
    trap 'rm -f "$scratch/next"; rmdir "$scratch"' EXIT
    ln -s "$cli_src" "$scratch/next" || exit 1
    [ "$(readlink "$cli_link")" = "$previous" ] || exit 1
    mv -fh "$scratch/next" "$cli_link" || exit 1
    [ "$(readlink "$cli_link")" = "$cli_src" ]
  )
  if [ -x "$cli_src" ]; then
    bin_dir="${HOME}/.local/bin"
    mkdir -p "$bin_dir"
    cli_link="${bin_dir}/con-cli"
    if [ -L "$cli_link" ] && [ "$(readlink "$cli_link")" = "$cli_src" ]; then
      cli_installed=1
    elif switch_direct_cli; then
      pass "selected  ${DIM}${cli_src}${R}"
      cli_installed=1
    elif [ -L "$cli_link" ] || [ -e "$cli_link" ]; then
      pass "kept existing  ${DIM}${cli_link}${R}"
    else
      ln -s "$cli_src" "$cli_link" \
        || fail "could not install con-cli into ${bin_dir}"
      pass "installed  ${DIM}${cli_link}${R}"
      cli_installed=1
    fi
  else
    pass "${DIM}note:${R}  ${B}con-cli${R} ${DIM}is not bundled in this release artifact${R}"
  fi

  if [ "$cli_installed" = "1" ]; then
    case ":${PATH:-}:" in
      *":${HOME}/.local/bin:"*) ;;
      *)
        printf "\n"
        pass "${DIM}note:${R}  ${B}~/.local/bin${R} ${DIM}is not on your PATH yet${R}"
        printf "          ${DIM}add this to your shell rc:${R}\n"
        printf "          ${DIM}export PATH=\"\$HOME/.local/bin:\$PATH\"${R}\n"
        ;;
    esac
  fi

  # Inspect PATH without running an unknown wrapper or changing shell preferences.
  if [ -x "$cli_src" ]; then
    active_cli=$(command -v con-cli 2>/dev/null || true)
    if [ -z "$active_cli" ]; then
      if [ "$cli_installed" != 1 ]; then
        pass "con-cli is not available on the current PATH"
      fi
      pass "bundled CLI  ${DIM}${cli_src}${R}"
    elif ! [ "$active_cli" -ef "$cli_src" ]; then
      pass "con-cli on PATH  ${DIM}${active_cli}${R}"
      pass "bundled CLI  ${DIM}${cli_src}${R}"
    fi
  fi

  # Launch
  printf "\n"
  if [ -t 1 ]; then
    printf '   \033[38;5;111m━━\033[38;5;105m━━\033[38;5;141m━━\033[38;5;177m━━\033[38;5;176m━━\033[38;5;170m━━\033[38;5;169m━━\033[38;5;205m━━\033[0m\n'
  else
    printf '   ────────────────\n'
  fi
  printf "\n"
  open "$target" 2>/dev/null && pass "launched — enjoy!" || true
  printf "\n"
  exit 0
fi

# ── Linux install ───────────────────────────────────────────────────────────
#
# Per-user install under ~/.local. Matches XDG conventions and avoids
# requiring sudo. The binary is self-contained; the only runtime
# dependencies are the GPUI Linux apt packages (libxcb-*, libxkbcommon,
# libwayland, libvulkan, libfreetype, libfontconfig) that ship on
# every modern desktop distro by default. We log the recommended apt
# install line at the end for users on minimal images.

extract_dir="${tmpdir}/extract"
mkdir -p "$extract_dir"

printf "   ${DIM}·${R}  extracting"
tar -xzf "$archive_path" -C "$extract_dir" 2>/dev/null \
  || fail "could not extract tarball"
printf "\r\033[K"
pass "extracted"

# The release tarball contains:
#   con-<version>-linux-<arch>/
#     con            (the binary)
#     con-cli        (control-plane CLI)
#     LICENSE
#     README.md
#     co.nowledge.con.desktop
#     co.nowledge.con.png
staged_root=""
for d in "$extract_dir"/*; do
  [ -d "$d" ] && [ -f "$d/con" ] && staged_root="$d" && break
done
[ -n "$staged_root" ] || fail "tarball layout unexpected — no con/ binary found"

bin_dir="${HOME}/.local/bin"
share_dir="${HOME}/.local/share"
apps_dir="${share_dir}/applications"
icons_dir="${share_dir}/icons/hicolor/256x256/apps"

mkdir -p "$bin_dir" "$apps_dir" "$icons_dir"

printf "   ${DIM}·${R}  installing"

target_bin="${bin_dir}/con"
target_cli="${bin_dir}/con-cli"
for file in con con-cli; do
  [ -f "$staged_root/$file" ] && [ -s "$staged_root/$file" ] && [ ! -L "$staged_root/$file" ] ||
    fail "missing or invalid $file in archive"
  [ ! -L "$bin_dir/$file" ] && { [ ! -e "$bin_dir/$file" ] || [ -f "$bin_dir/$file" ]; } ||
    fail "existing $file is managed elsewhere"
done
# Share the updater lock with the running Linux application.
if command -v flock >/dev/null 2>&1; then
  [ ! -L "$bin_dir/.con-update.lock" ] || fail "unexpected installation lock"
  exec 9>> "$bin_dir/.con-update.lock"
  flock -n 9 || fail "close con before reinstalling"
elif [ -e "$target_bin" ] || [ -e "$target_cli" ]; then
  fail "install util-linux (flock) before replacing con"
fi
# Keep both originals on the same filesystem until the pair is committed.
swap="$bin_dir/.con-install"
mkdir -m 700 "$swap" || fail "check for an unfinished installation at $swap"
tmp_bin="$swap/con"
tmp_cli="$swap/con-cli"
finish_pair() {
  if [ -f "$swap/applying" ]; then
    for file in con-cli con; do
      if [ ! -e "$swap/$file" ]; then
        if [ -e "$swap/$file.old" ]; then
          mv -f "$swap/$file.old" "$bin_dir/$file" || { echo "Previous files retained at $swap" >&2; return; }
        else
          rm -f "$bin_dir/$file" || return
        fi
      fi
    done
  fi
  rm -rf "$swap"
}
trap 'finish_pair; cleanup' EXIT
for file in con con-cli; do
  cp "$staged_root/$file" "$swap/$file"
  chmod +x "$swap/$file"
  if [ -e "$bin_dir/$file" ]; then
    ln "$bin_dir/$file" "$swap/$file.old"
  fi
done
touch "$swap/applying"
mv -f "$tmp_bin" "$target_bin" || fail "could not install con binary"
mv -f "$tmp_cli" "$target_cli" || fail "could not install con-cli binary"
rm "$swap/applying"
trap cleanup EXIT
finish_pair
exec 9>&-

# Desktop entry — handles "con shows up in the launcher" and
# "double-clicking a `con://` URL". The desktop-file basename must match the
# runtime Wayland app_id, and StartupWMClass must match on X11, otherwise Linux
# desktops can show duplicate launcher icons or fail to group windows.
linux_app_id="co.nowledge.con"
if [ -f "$staged_root/${linux_app_id}.desktop" ]; then
  sed -e "s|^TryExec=.*|TryExec=${target_bin}|" \
      -e "s|^Exec=.*|Exec=${target_bin} %U|" "$staged_root/${linux_app_id}.desktop" \
    > "${apps_dir}/${linux_app_id}.desktop"
  chmod 644 "${apps_dir}/${linux_app_id}.desktop"
  rm -f "${apps_dir}/con.desktop"
elif [ -f "$staged_root/con.desktop" ]; then
  # Legacy tarballs before the reverse-DNS app_id change shipped con.desktop.
  # Preserve compatibility when CON_INSTALL_VERSION points at an older release.
  sed -e "s|^TryExec=.*|TryExec=${target_bin}|" \
      -e "s|^Exec=.*|Exec=${target_bin} %U|" "$staged_root/con.desktop" \
    > "${apps_dir}/con.desktop"
  chmod 644 "${apps_dir}/con.desktop"
  rm -f "${apps_dir}/${linux_app_id}.desktop"
fi

if [ -f "$staged_root/${linux_app_id}.png" ]; then
  cp "$staged_root/${linux_app_id}.png" "${icons_dir}/${linux_app_id}.png"
elif [ -f "$staged_root/con.png" ]; then
  # Releases through beta.89 used the short icon name. Keep explicit-version
  # installs working whether their desktop entry refers to `con` or the
  # reverse-DNS application id used by current releases.
  cp "$staged_root/con.png" "${icons_dir}/con.png"
  cp "$staged_root/con.png" "${icons_dir}/${linux_app_id}.png"
fi

# Refresh the desktop database so the new .desktop file is picked up
# by GNOME / KDE / xfce launchers without a logout. Best-effort —
# headless / minimal environments may not have these tools.
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$apps_dir" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t -q "${share_dir}/icons/hicolor" >/dev/null 2>&1 || true
fi

printf "\r\033[K"
pass "installed  ${DIM}${target_bin}${R}"
if [ -n "${target_cli:-}" ]; then
  pass "installed  ${DIM}${target_cli}${R}"
fi

# ── PATH check ──────────────────────────────────────────────────────────────

case ":${PATH:-}:" in
  *":${bin_dir}:"*) ;;
  *)
    printf "\n"
    pass "${DIM}note:${R}  ${B}~/.local/bin${R} ${DIM}is not on your PATH yet${R}"
    printf "          ${DIM}add this to your shell rc:${R}\n"
    printf "          ${DIM}export PATH=\"\$HOME/.local/bin:\$PATH\"${R}\n"
    ;;
esac

# ── Launch ──────────────────────────────────────────────────────────────────

printf "\n"
if [ -t 1 ]; then
  printf '   \033[38;5;111m━━\033[38;5;105m━━\033[38;5;141m━━\033[38;5;177m━━\033[38;5;176m━━\033[38;5;170m━━\033[38;5;169m━━\033[38;5;205m━━\033[0m\n'
else
  printf '   ────────────────\n'
fi
printf "\n"

# Don't auto-launch on Linux — the user might be on a headless box,
# in a CI runner, or piping the install through `ssh host -- sh -c
# "curl ... | sh"` from a desktop shell that has no DISPLAY of its
# own. Just tell them how to start it.
pass "run  ${B}con${R}  ${DIM}from any terminal — enjoy!${R}"
printf "\n"
