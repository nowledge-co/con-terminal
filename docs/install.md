# Install con

macOS is the primary supported platform today. Windows and Linux
builds are available as previews.

Each desktop installer includes the app and `con-cli`. The CLI is used by scripts,
test runners, and external agent orchestrators to talk to a running con session.

Use the official installer when you want the latest release as soon as it ships.
Community packages are convenient if they already fit your system workflow, but
they may trail the GitHub release for a short time.

### Reinstalling from a release

Close con before running a direct installer again. To stay on the current
channel, use **Settings → General → Updates** instead. The direct scripts use
GitHub Latest unless you set `CON_INSTALL_VERSION` to an exact release such as
`0.1.0-beta.254` in the shell running the script. An optional leading `v` works
on all three platforms. A missing release never falls back to Latest.

The scripts check the archive against its release SHA-256 manifest before
opening it. The manifest comes from the same release and detects download
errors. macOS also checks the signing team and bundle identity. Older releases
without checksums or a companion CLI require manual installation.

If a previous install was interrupted, keep the recovery folder mentioned by
the installer until you have checked both executables. On Linux, replacing an
existing installation requires `flock` from util-linux. Use the original package
manager for managed installations.

## Platform support

| Platform | What to expect |
| --- | --- |
| macOS | The primary desktop build embeds Ghostty. Keep the app and its bundled CLI together when moving an installation. |
| Windows preview | Beta builds with automatic GPU transfer try it for opaque frames. The x64 ZIP uses a signed update archive. The executables themselves do not carry Authenticode signatures. If content is missing or stale, set `CON_EXPERIMENTAL_D3D11=0` and restart con to use the compatibility renderer. |
| Linux preview | The portable updater covers the default per-user install. Use Flatpak or your package manager for managed builds. Include your display server (X11, Wayland or WSLg) and scale when reporting a display problem. Running a WSL shell inside Windows con uses the Windows renderer. |
| Phone and tablet | The companion connects to a running desktop. Its keyboard, screen size and network connection affect the experience. [Check the connection and input mode](mobile-access.md#connection-or-input-problems). |

Windows and Linux display static Kitty graphics. Programs that animate images
or position them with Unicode placeholders may show a still image or missing
content. This limitation concerns program output, independently of image paste.

## Phones and tablets

[Download con for Android](https://con.nowledge.co/download/android) on Android 9
or later. Open the signed APK and follow Android’s installation prompt. The app
checks GitHub Releases for updates and lets you choose when to install.

On iPhone or iPad, scan the invitation with Camera and open it in Safari.
For the native companion, [join the public TestFlight group](https://testflight.apple.com/join/am1WZ2dx) when a build is available.
[Pair your phone with a desktop](mobile-access.md).

## macOS with Homebrew

```sh
brew install --cask nowledge-co/tap/con
```

The [Nowledge tap](https://github.com/nowledge-co/homebrew-tap) installs
`con.app` and links `con-cli`. Run `brew update` and
`brew upgrade --cask --greedy nowledge-co/tap/con` to update through
Homebrew. Check `type -a con-cli` if you previously used the direct installer.

To switch from Beta, quit con Beta, run `brew uninstall --cask con-beta`
without `--zap`, then install the Stable cask. For the reverse direction,
uninstall `con` and install `nowledge-co/tap/con-beta`. These casks both
link `con-cli`. Open a fresh shell and check `type -a con-cli` after switching.

The direct installer checks Homebrew’s standard prefixes and
`HOMEBREW_PREFIX` for a cask pointing to the destination app. If it finds
one, update through Homebrew. To move to a direct install, quit con and
uninstall that cask without `--zap` first.

## macOS direct install

```sh
curl -fsSL https://con-releases.nowledge.co/install.sh | sh
```

This installs con into `/Applications`. The installer adds `~/.local/bin/con-cli`
if that path is free. If another CLI takes precedence, the installer lists both
paths without changing their order. Run `type -a con-cli` to check
which one your shell uses. To run the Beta companion directly, use
`"/Applications/con Beta.app/Contents/MacOS/con-cli" --version`.
Installing another channel keeps your existing CLI. To move a direct
installer link to a specific release, set both `CON_INSTALL_VERSION` and
`CON_INSTALL_CLI` on the installer process. Use `beta` for a Beta version or
`stable` for a published Stable version. For example, with the exact Beta
version in `$VERSION`:

```sh
curl -fsSL https://con-releases.nowledge.co/install.sh | CON_INSTALL_VERSION="$VERSION" CON_INSTALL_CLI=beta sh
```

This reinstalls that app version. It can switch an active direct link between
the two apps. It leaves custom wrappers and Homebrew links alone. To switch
back, repeat with the previous version and its channel. Check `con-cli --version`
before sending commands.

You can also download the DMG from
[Releases](https://github.com/nowledge-co/con-terminal/releases).

## Windows preview

### Official installer

```powershell
irm https://con-releases.nowledge.co/install.ps1 | iex
```

This installs `con-app.exe` and `con-cli.exe` into the same PATH directory.

If an older package such as beta.255 reports a missing `VCRUNTIME140.dll`,
install the [Microsoft Visual C++ x64 Redistributable](https://aka.ms/vc14/vc_redist.x64.exe)
and reopen con from the Start menu. You can keep your existing installation.

### Scoop

Scoop users can install Con from the community-maintained `jam` bucket:

```powershell
scoop bucket add jam https://github.com/EFLKumo/jam
scoop install jam/con-terminal
```

The Scoop manifest is maintained by
[`EFLKumo`](https://github.com/EFLKumo) in
[`EFLKumo/jam`](https://github.com/EFLKumo/jam). It installs Con as a portable
app and adds both `con-app` and `con-cli` to your PATH.

Windows is still early. Follow the
[Windows tracker](https://github.com/nowledge-co/con-terminal/issues/34) for
current limits and fixes.

## Linux preview

### Official installer

```sh
curl -fsSL https://con-releases.nowledge.co/install.sh | sh
```

This installs `con` and `con-cli` into `~/.local/bin`, registers the desktop
launcher, and refreshes the app icon. You can also download the Linux tarball
from the latest
[Release](https://github.com/nowledge-co/con-terminal/releases).

### Wayland window frames

On Niri, con asks the compositor to manage the frame. Enable
`prefer-no-csd` in Niri to make this available. To restore con’s own frame
and caption buttons, launch with `CON_WAYLAND_DECORATIONS=client con`.

Other Wayland desktops keep con’s integrated frame by default. To request
the compositor’s frame for one launch, run `CON_WAYLAND_DECORATIONS=server con`.
If the compositor does not support server decorations, con keeps its own
controls. This option has no effect on X11.

### Mandara

[Mandara 0.71.0](https://github.com/theHamdiz/mandara/releases/tag/v0.71.0)
and later can install and update con on x86_64 and ARM64. Open **Studio →
Applications → Mandara apps** and choose con. If the entry is missing on an
older version, use **Studio → About → Update now** first.

Making con your default terminal and syncing colors are independent choices.
To follow desktop colors, enable color sync in Mandara and select the
`mandara` theme once in con. Open windows then follow theme changes.

### Flatpak (Official Repository)

You can install con from the official self-hosted Flatpak repository:

```sh
# Add the remote (with signature verification for Flatpak >= 1.17)
flatpak remote-add --user \
  --signature-lookaside=https://con-releases.nowledge.co/flatpak/sigs \
  con-terminal https://con-releases.nowledge.co/flatpak/con-terminal.flatpakrepo

# Install con terminal
flatpak install --user con-terminal co.nowledge.con
```

For older Flatpak clients (< 1.17):

```sh
flatpak remote-add --if-not-exists --user --no-gpg-verify \
  con-terminal oci+https://con-releases.nowledge.co/flatpak
flatpak install --user con-terminal co.nowledge.con
```

### Arch Linux / AUR

Arch users can install the community AUR package:

```sh
yay -S con-bin
```

`paru -S con-bin` works as well. The AUR package is maintained by
[`czyt`](https://aur.archlinux.org/account/czyt), and the package page is
[`con-bin`](https://aur.archlinux.org/packages/con-bin).

Linux is in preview. Follow the
[Linux tracker](https://github.com/nowledge-co/con-terminal/issues/18) for
current limits and fixes.

## Updates

In **Settings → General → Updates**, **Installed channel** shows whether you
are running Stable or Beta. Choose **Preview Stable** or **Preview Beta** to
check the other channel for your platform and read its release notes. If no
release is available yet or the other version is older, con tells you.
Previewing never changes your channel, downloads an installer or schedules a
restart. You can cancel a check while it runs.

On direct per-user Windows and Linux installs, a newer release on the other
channel offers **Download Stable** or **Download Beta**. After verification,
choose **Restart into Stable** or **Restart into Beta** to switch. **Discard**
keeps your current channel. Recovery from an interrupted replacement keeps
the backups and does not offer Discard. If the other channel is behind, check
again later. No change is scheduled.

On macOS, **con → Update Channel…** opens the same settings. Choose
**Preview Stable**, then **Download Stable** when a newer version is available.
Open the disk image and drag **con** to Applications. Quit **con Beta**
before opening **con**. Keep both apps until you have checked your sessions.
The apps share con data, but macOS may ask for permissions again.
Sparkle updates each app separately. Check `type -a con-cli` if you use
the CLI. To select Beta later, preview Beta and follow the same steps
when it has a newer version.

If you installed through [Homebrew](#macos-with-homebrew) or another package
manager, switch through that manager instead. Desktop channels do not
change your mobile updates.

**Settings → General → Updates** includes **Automatically Check for Updates**.
Turn it off to stop background checks; **Check for Updates…** remains available
when you want to check manually. This preference applies immediately and survives
restarting con. Checks are enabled by default, but do not authorize installation.
con requires an explicit installation decision for each release and does not
silently download or install updates in the background.

On macOS, use **Check for Updates…** in the app menu. Sparkle shows the
target version’s release notes before installation.

Official per-user Windows/Linux installations use **Settings → General →
Updates**, also opened by **Check for Updates…** in the app menu.
Review the changes, download while continuing to work, then choose
**Restart and update** after verification completes. You can cancel a download,
skip a version, or discard a prepared download. Installation does not open a
PowerShell console or rerun the first-install script.

Restarting closes running terminals and agents. Native conversation recovery
follows your existing recovery settings; it does not keep processes running.
Tabs from multiple windows are retained, using the current single-window
restore format.

For Flatpak, AUR, Scoop, system-managed or custom installations, use the original
installation method. con shows update information but does not silently replace
those installations.

## Shell integration

con embeds Ghostty's shell-integration scripts and tries to auto-inject them
into the shells it spawns. Most users will never notice: Ghostty handles this
through `ZDOTDIR` for zsh, `XDG_DATA_DIRS` for fish, and `--rcfile` for bash.

Auto-injection can be skipped, though, when something else owns the shell
startup path: tmux, `exec zsh`, login-shell mode, a framework that resets
`ZDOTDIR`, and similar setups. When that happens, con still works as a
terminal, but it loses shell metadata: new panes may open at `$HOME`, the
sidebar may miss the foreground process or cwd, and AI tab labels have less
context.

You can check whether integration loaded in a fresh con tab:

- zsh: `echo $precmd_functions | grep _ghostty_precmd`
- bash: `declare -F | grep __ghostty_precmd`
- fish: `functions -a | grep __ghostty_mark_prompt_start`

If the command prints nothing, source the integration script explicitly. Add
the line for your shell to its startup file, save it, and open a new tab:

**zsh** (`~/.zshrc`):

```zsh
[[ -n $GHOSTTY_RESOURCES_DIR ]] && \
  source "$GHOSTTY_RESOURCES_DIR/shell-integration/zsh/ghostty-integration"
```

**bash** (`~/.bashrc`):

```bash
if [[ -n "$GHOSTTY_RESOURCES_DIR" ]]; then
  builtin source "$GHOSTTY_RESOURCES_DIR/shell-integration/bash/ghostty.bash"
fi
```

If you run bash as a login shell, put the same snippet in `~/.bash_profile` or
`~/.profile`, or make that file source `~/.bashrc`. Login bash does not always
read `~/.bashrc` on its own.

**fish** (`~/.config/fish/config.fish`):

```fish
if set -q GHOSTTY_RESOURCES_DIR; and string length -q -- "$GHOSTTY_RESOURCES_DIR"
    source "$GHOSTTY_RESOURCES_DIR/shell-integration/fish/vendor_conf.d/ghostty-shell-integration.fish"
end
```

`$GHOSTTY_RESOURCES_DIR` resolves correctly under both the installed app
bundle and a `cargo run` debug build, so the same line works in either.

## Build from source

If you want to build or change con itself, use the
[contributor quickstart](https://github.com/nowledge-co/con-terminal/blob/main/HACKING.md)
in the source repo.
