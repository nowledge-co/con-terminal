# Changelog

All notable changes to con are documented here.

## `v1.0.7-beta.258` - 2027-01-02

### Changed

- Desktop Settings now uses clearer labels for shortcuts, fonts, and session recovery. Under **Configuration**, you can open the active file or review a Ghostty import separately. _(PR [#791](https://github.com/nowledge-co/con-terminal/pull/791) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- On phones and tablets, table lines stay connected where horizontal and vertical strokes of different weights meet. Update the paired desktop and reopen the session. _(PR [#790](https://github.com/nowledge-co/con-terminal/pull/790) by [@wey-gu](https://github.com/wey-gu))_

## `v1.0.6` - 2027-01-02

### Fixed

- Linux and Windows now honor `scrollback-limit-bytes` and `scrollback-limit-lines` for new terminals. History defaults to 50 MB per surface. Open a new terminal after changing the limits. _(PR [#789](https://github.com/nowledge-co/con-terminal/pull/789) by [@wey-gu](https://github.com/wey-gu))_

## `v1.0.5` - 2027-01-02

### Changed

- In **Settings → General → Updates**, turn **Beta updates** on for Beta or off for Stable. con checks for a newer version before offering the download. You choose when to install it. Automatic checks have their own switch. _(PR [#788](https://github.com/nowledge-co/con-terminal/pull/788) by [@wey-gu](https://github.com/wey-gu))_

## `v1.0.4` - 2027-01-02

### Fixed

- Fixed a macOS installation failure that could make con appear damaged after copying it from the disk image into Applications with Finder. Replace the affected app with the new copy. _(PR [#787](https://github.com/nowledge-co/con-terminal/pull/787) by [@wey-gu](https://github.com/wey-gu))_
- macOS ZIP downloads now include Apple's notarization ticket so macOS can verify the app on first launch without a network connection. _(PR [#786](https://github.com/nowledge-co/con-terminal/pull/786) by [@wey-gu](https://github.com/wey-gu))_
- On phones and tablets, terminal borders now stay connected across rows, including rounded corners and double lines. Update the paired desktop and reopen the mobile session to get the fix. _(PR [#784](https://github.com/nowledge-co/con-terminal/pull/784) by [@wey-gu](https://github.com/wey-gu))_

## `v1.0.2` - 2027-01-01

### Fixed

- On Linux with Niri, con now asks the compositor to manage Wayland window decorations so tiled windows can avoid the thick grey frame. Set `CON_WAYLAND_DECORATIONS=client` to keep the previous appearance. _(PR [#783](https://github.com/nowledge-co/con-terminal/pull/783) by [@wey-gu](https://github.com/wey-gu))_

## `v1.0.0` - 2027-01-01

Welcome to con 1.0. New desktop installs default to Stable. Existing Beta installs keep receiving Beta updates.

### Moving from Beta

- In beta.257, open **Settings → General → Updates → Preview Stable**. On macOS, download con and quit con Beta before opening it. On direct Windows and Linux installs, choose **Download Stable**, then **Restart into Stable**. For managed installs, follow the [installation guide](https://con.nowledge.co/docs/install/#updates). _(PR [#781](https://github.com/nowledge-co/con-terminal/pull/781) by [@wey-gu](https://github.com/wey-gu))_

### In this release

- **CJK fonts.** con looks for regional fonts for Chinese, Japanese and Korean after trying your configured fallbacks. _(PR [#755](https://github.com/nowledge-co/con-terminal/pull/755) by [@wey-gu](https://github.com/wey-gu))_
- **Windows.** Choose direct or compatible frame transfer in Settings. Stable defaults to the compatible path. _(PR [#761](https://github.com/nowledge-co/con-terminal/pull/761) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile.** Solid blocks in terminal progress bars meet edge to edge, including at fractional zoom. Update the paired desktop to get the fix. _(PR [#781](https://github.com/nowledge-co/con-terminal/pull/781) by [@wey-gu](https://github.com/wey-gu))_
- **Linux.** Terminal rows now follow the line height of your font, so more lines fit in a pane and spacing is closer to Ghostty. The bundled font gets tighter rows too. _(PR [#772](https://github.com/nowledge-co/con-terminal/pull/772) by [@venator](https://github.com/venator))_

## `v0.1.0-beta.257` - 2027-01-01

To switch to Stable once 1.0 is available, install this update, then open **Settings → General → Updates → Preview Stable**. You can keep receiving Beta updates without changing anything.

### Changed

- **macOS.** Choose **con → Update Channel…** to see the other release and download its installer. If you use Homebrew, [switch casks](https://con.nowledge.co/docs/install/#macos-with-homebrew). _(PR [#781](https://github.com/nowledge-co/con-terminal/pull/781) by [@wey-gu](https://github.com/wey-gu))_
- **Linux.** Terminal rows now follow the line height of your font, so more lines fit in a pane and spacing is closer to Ghostty. The bundled font gets tighter rows too. _(PR [#772](https://github.com/nowledge-co/con-terminal/pull/772) by [@venator](https://github.com/venator))_
- **CJK fonts.** con looks for regional fonts for Chinese, Japanese and Korean after trying your configured fallbacks. _(PR [#755](https://github.com/nowledge-co/con-terminal/pull/755) by [@wey-gu](https://github.com/wey-gu))_
- **Windows.** Choose direct or compatible frame transfer in Settings. Stable defaults to the compatible path. _(PR [#761](https://github.com/nowledge-co/con-terminal/pull/761) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile.** Solid blocks in terminal progress bars meet edge to edge, including at fractional zoom. Update the paired desktop to get the fix. _(PR [#781](https://github.com/nowledge-co/con-terminal/pull/781) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.256` - 2026-12-30

### Fixed

- **Windows.** The app and CLI now include the Visual C++ runtime they need. Fresh PCs can start con without installing the redistributable separately. The installer also reports early launch failures. _(PR [#745](https://github.com/nowledge-co/con-terminal/pull/745) by [@wey-gu](https://github.com/wey-gu))_

- **Windows and Linux.** If an update fails during startup, con can restore the previous app and CLI together. You can also retry an interrupted channel switch with the previous CLI. _(PR [#741](https://github.com/nowledge-co/con-terminal/pull/741) by [@wey-gu](https://github.com/wey-gu), PR [#730](https://github.com/nowledge-co/con-terminal/pull/730) by [@wey-gu](https://github.com/wey-gu))_

### Added

- **Updates.** Direct per-user installs on Windows and Linux can switch channels in Settings → General → Updates when a newer build is available. Review the release notes, download the build, then confirm the restart or discard it. Stable is not available yet. _(PR [#729](https://github.com/nowledge-co/con-terminal/pull/729) by [@wey-gu](https://github.com/wey-gu), PR [#736](https://github.com/nowledge-co/con-terminal/pull/736) by [@wey-gu](https://github.com/wey-gu), PR [#738](https://github.com/nowledge-co/con-terminal/pull/738) by [@wey-gu](https://github.com/wey-gu))_

- **CLI.** Use `con-cli surfaces send-text --submit` to send a single line and press Enter in one command. _(PR [#734](https://github.com/nowledge-co/con-terminal/pull/734) by [@wey-gu](https://github.com/wey-gu))_

- **macOS.** When installing a specific version, set `CON_INSTALL_CLI=beta` to point the direct installer’s CLI link at that Beta build. Existing Homebrew links and custom wrappers stay in place. _(PR [#737](https://github.com/nowledge-co/con-terminal/pull/737) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.255` - 2026-12-30

### Added

- **Updates.** In Settings → General → Updates, preview the other channel’s version and release notes without switching channels or downloading an installer. _(PR [#712](https://github.com/nowledge-co/con-terminal/pull/712) by [@wey-gu](https://github.com/wey-gu))_

- **Windows preview.** Set `CON_EXPERIMENTAL_D3D11=1` before launching con to try direct GPU transfer for opaque terminals. Unset it and restart to return to the default renderer. _(PR [#716](https://github.com/nowledge-co/con-terminal/pull/716) by [@wey-gu](https://github.com/wey-gu))_

- **CLI.** Run `con-cli asset-notices` offline to read the bundled font, icon and runtime licenses. _(PR [#718](https://github.com/nowledge-co/con-terminal/pull/718) by [@wey-gu](https://github.com/wey-gu), PR [#727](https://github.com/nowledge-co/con-terminal/pull/727) by [@wey-gu](https://github.com/wey-gu))_

### Changed

- **Settings.** Navigation labels and form controls now line up across narrow and wide desktop windows. _(PR [#713](https://github.com/nowledge-co/con-terminal/pull/713) by [@wey-gu](https://github.com/wey-gu))_

- **Direct installs.** The install scripts now require a matching SHA-256 checksum list and the companion CLI. Install older releases missing either file manually. Linux also requires `flock` from util-linux. If replacement fails, the scripts restore the previous binaries. _(PR [#720](https://github.com/nowledge-co/con-terminal/pull/720) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Windows and Linux.** Retrying an interrupted update while another window is still open no longer launches an extra instance after the wait times out. _(PR [#719](https://github.com/nowledge-co/con-terminal/pull/719) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.254` - 2026-12-29

### Added

- **Mobile.** Hold a word in the terminal to select it, adjust the selection and copy it. Update the paired desktop and reopen the terminal to use this with your existing phone or tablet app. _(PR [#708](https://github.com/nowledge-co/con-terminal/pull/708) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **macOS.** Installing or opening a second channel preserves an existing `con-cli` link or custom wrapper. _(PR [#707](https://github.com/nowledge-co/con-terminal/pull/707) by [@wey-gu](https://github.com/wey-gu))_

- **macOS.** Opening Stable, Beta or Dev no longer redirects automatic Codex, Claude Code or Antigravity launchers in another channel’s terminals. _(PR [#709](https://github.com/nowledge-co/con-terminal/pull/709) by [@wey-gu](https://github.com/wey-gu))_

- **macOS.** The direct installer shows both paths when your shell finds another `con-cli` before the bundled one. _(PR [#710](https://github.com/nowledge-co/con-terminal/pull/710) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.253` - 2026-12-29

### Added

- **macOS.** In a new local zsh terminal, con can now link an Antigravity CLI conversation to its pane. Once linked, restarting con resumes that exact conversation with `agy --resume`. This requires a saved conversation in the default local store. _(PR [#706](https://github.com/nowledge-co/con-terminal/pull/706) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Windows and Linux.** The updater rejects releases from the wrong channel. Stale downloads no longer block newer updates, and an interrupted installation takes priority over new downloads. _(PR [#704](https://github.com/nowledge-co/con-terminal/pull/704) by [@wey-gu](https://github.com/wey-gu))_

- **Homebrew.** The Stable and Beta casks check their own feeds and flag conflicts over the shared `con-cli` command. Newly generated casks keep shared settings when removed with `--zap`. _(PR [#705](https://github.com/nowledge-co/con-terminal/pull/705) by [@wey-gu](https://github.com/wey-gu))_

### Changed

- **Downloads.** Once Stable is available, subsequent Beta releases will stay off the default download path. _(PR [#703](https://github.com/nowledge-co/con-terminal/pull/703) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.252` - 2026-12-29

### Fixed

- **Windows.** A prompt or the last line of output could take more than a second to appear after a program stopped writing. con now requests another frame to finish displaying that output. _(PR [#702](https://github.com/nowledge-co/con-terminal/pull/702) by [@wey-gu](https://github.com/wey-gu))_

- **CLI.** con-cli now rejects mismatched or contradictory replies from the desktop app. It reports the error without repeating the command. _(PR [#697](https://github.com/nowledge-co/con-terminal/pull/697) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.251` - 2026-12-28

### Changed

- **Terminal.** Busy background tabs on Windows and Linux can wait until you switch back to refresh their display. Programs and notifications continue to run. _(PR [#690](https://github.com/nowledge-co/con-terminal/pull/690) by [@wey-gu](https://github.com/wey-gu), PR [#692](https://github.com/nowledge-co/con-terminal/pull/692) by [@wey-gu](https://github.com/wey-gu))_

- **Tabs and panes.** con does less work checking open terminals. On macOS, idle panes also avoid copying unchanged titles and paths. _(PR [#691](https://github.com/nowledge-co/con-terminal/pull/691) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Saved sessions.** If another con process owns your saved layout, the new window opens in Temporary mode. The title bar warns you when layout or history changes cannot be saved. _(PR [#684](https://github.com/nowledge-co/con-terminal/pull/684) by [@wey-gu](https://github.com/wey-gu))_

- **Recovery.** con keeps a previous good copy of your layout and command history, and protects the original files if a save fails. _(PR [#682](https://github.com/nowledge-co/con-terminal/pull/682) by [@wey-gu](https://github.com/wey-gu), PR [#683](https://github.com/nowledge-co/con-terminal/pull/683) by [@wey-gu](https://github.com/wey-gu), PR [#685](https://github.com/nowledge-co/con-terminal/pull/685) by [@wey-gu](https://github.com/wey-gu))_

- **Windows and Linux updates.** If an update rolls back, con keeps the recovery files until it can safely restore and relaunch the previous version. _(PR [#686](https://github.com/nowledge-co/con-terminal/pull/686) by [@wey-gu](https://github.com/wey-gu))_

### Added

- **Troubleshooting.** A new guide explains how to restore Ctrl shortcuts after a terminal app leaves extended keyboard reporting enabled. _(PR [#689](https://github.com/nowledge-co/con-terminal/pull/689) by [@wey-gu](https://github.com/wey-gu))_

- **Windows diagnostics.** You can now summarize rendering timings locally and share the numbers without sending the original log. _(PR [#687](https://github.com/nowledge-co/con-terminal/pull/687) by [@wey-gu](https://github.com/wey-gu), PR [#688](https://github.com/nowledge-co/con-terminal/pull/688) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.250` - 2026-12-28

### Added

- **Linux.** A standalone ARM64 tarball joins the x86_64 one, with checksums and in-app updates. The install script picks the right one. _(PR [#677](https://github.com/nowledge-co/con-terminal/pull/677) by [@theHamdiz](https://github.com/theHamdiz))_

### Fixed

- **Linux.** When the font a desktop launcher passes with `--default-font` isn't installed, con keeps its built-in font, so text stays evenly spaced. _(PR [#680](https://github.com/nowledge-co/con-terminal/pull/680) by [@theHamdiz](https://github.com/theHamdiz))_

## `v0.1.0-beta.249` - 2026-12-28

### Added

- **Windows and Linux.** Open windows now pick up edits to the active theme file without restarting con. _(PR [#676](https://github.com/nowledge-co/con-terminal/pull/676) by [@theHamdiz](https://github.com/theHamdiz))_

### Changed

- **Windows and Linux.** When several themes change together, con scans the directory once per batch. _(PR [#679](https://github.com/nowledge-co/con-terminal/pull/679) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Session recovery.** If con cannot read your saved layout, opening a fresh window leaves the original file intact. A failed update restore also keeps its snapshot for recovery. _(PR [#675](https://github.com/nowledge-co/con-terminal/pull/675) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.248` - 2026-12-28

### Added

- **Linux.** Start with `con --terminal-only` to hide the agent panel and input bar and defer model catalogue refreshes, AI suggestions and tab summaries. Desktop launchers can pass `--default-font "CaskaydiaCove Nerd Font Mono"` without overriding your preferences. Thanks to [@theHamdiz](https://github.com/theHamdiz) for testing con on Mandara. _(PR [#673](https://github.com/nowledge-co/con-terminal/pull/673) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Linux.** Oversized symbols such as →, ● and ✗ now fit their cells without clipping adjacent text. _(PR [#673](https://github.com/nowledge-co/con-terminal/pull/673) by [@wey-gu](https://github.com/wey-gu))_
- **History.** con now saves its command history atomically and preserves unreadable files for recovery. _(PR [#672](https://github.com/nowledge-co/con-terminal/pull/672) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.247` - 2026-12-28

### Added

- **Mobile.** Tap the clipboard beside Ctrl to paste without pressing Return. Review multiline text in Compose or preview an image before sending. Update the paired desktop to get the shortcut. _(PR [#661](https://github.com/nowledge-co/con-terminal/pull/661) by [@wey-gu](https://github.com/wey-gu))_
- **Windows.** Set `CON_WIN32_INPUT=1` before launching con to try native key records for navigation keys and F1–F12 in programs that request Win32 input mode. _(PR [#660](https://github.com/nowledge-co/con-terminal/pull/660) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Flatpak.** Repository publication now retries when a desktop update feed changes during deployment. _(PR [#662](https://github.com/nowledge-co/con-terminal/pull/662) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.246` - 2026-12-28

### Changed

- **Linux.** The terminal reuses glyph positions when repainting plain text. Underlines and strikethroughs keep their existing layout. _(PR [#658](https://github.com/nowledge-co/con-terminal/pull/658) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Windows and Linux.** Input methods can now read the text being composed. Cancelling composition clears the preview, and Windows locates the candidate window without waiting for a fresh terminal snapshot. _(PR [#658](https://github.com/nowledge-co/con-terminal/pull/658) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.245` - 2026-12-27

### Added

- **Terminal profiles.** Save named shells and WSL distributions with separate arguments and starting directories in your private con configuration. Thank you to Eric for the profile design and compatibility tests. _(PR [#275](https://github.com/nowledge-co/con-terminal/pull/275) by [@Eric-Song-Nop](https://github.com/Eric-Song-Nop))_
- **Shell selection on Windows and Linux.** Choose a default in Settings → General → Terminal, or search Profiles in the command palette to open a single tab or split with a different shell. _(PR [#651](https://github.com/nowledge-co/con-terminal/pull/651) by [@wey-gu](https://github.com/wey-gu))_

### Changed

- **Windows and Linux.** Split panes now have rounded corners, matching gaps and a session icon beside each title. The resize grip appears on hover or drag. _(PR [#656](https://github.com/nowledge-co/con-terminal/pull/656) by [@wey-gu](https://github.com/wey-gu))_
- **Settings.** Downloads show the version and progress in MB. _(PR [#656](https://github.com/nowledge-co/con-terminal/pull/656) by [@wey-gu](https://github.com/wey-gu))_
- **Terminal rendering.** Linux reuses matching text layouts as rows scroll. Windows keeps wide glyphs and the cursor in drawing order without sorting the entire grid each frame. _(PR [#651](https://github.com/nowledge-co/con-terminal/pull/651) by [@wey-gu](https://github.com/wey-gu))_
- **Windows and Linux.** Ghostty VT 1.1.0 reuses unchanged rows while you type, scroll, or follow live output. _(PR [#652](https://github.com/nowledge-co/con-terminal/pull/652) by [@wey-gu](https://github.com/wey-gu))_
- **Drawing.** Windows updates smaller regions for local edits. Linux draws the terminal grid in one canvas to reduce layout work. _(PR [#653](https://github.com/nowledge-co/con-terminal/pull/653) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Panes.** Nested dividers now follow the pointer over the full drag distance. _(PR [#656](https://github.com/nowledge-co/con-terminal/pull/656) by [@wey-gu](https://github.com/wey-gu))_
- **Scrollbars.** Windows keeps tracking a drag across pane edges. Linux and Windows share the same scrollbar behavior. _(PR [#654](https://github.com/nowledge-co/con-terminal/pull/654) by [@wey-gu](https://github.com/wey-gu))_
- **Recent output.** Windows and Linux keep Chinese text and emoji intact across split reads and avoid copying the entire recent-output buffer on every write. _(PR [#655](https://github.com/nowledge-co/con-terminal/pull/655) by [@wey-gu](https://github.com/wey-gu))_
- **macOS.** Disk images preserve accented theme names so the installed app passes signature verification. _(PR [#657](https://github.com/nowledge-co/con-terminal/pull/657) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.242` - 2026-12-27

### Fixed

- **Mobile dictation.** In recognized agent sessions on iPhone and iPad, Auto now lets your keyboard correct words at the terminal cursor before Return sends the final text. Terminal shortcuts also commit pending text. For immediate keystrokes and slash suggestions, choose Settings → Keyboard input → Live keys. Update desktop con and reopen the mobile session. _(PR [#650](https://github.com/nowledge-co/con-terminal/pull/650) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.241` - 2026-12-26

### Fixed

- **Mobile terminal paths.** The subtitle now follows the selected terminal’s working directory. Switching panes updates the path, and long paths keep the project name visible. Sessions and pane previews use the same labels. Update desktop con and reopen the mobile session to see the change. _(PR [#649](https://github.com/nowledge-co/con-terminal/pull/649) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.240` - 2026-12-25

### Changed

- **Compact vertical tabs.** Hovering over a single-pane tab now expands the sidebar without opening a second popover. Tabs with multiple panes still show a card where you can switch panes. Pinned and horizontal tabs keep their usual previews. _(PR [#648](https://github.com/nowledge-co/con-terminal/pull/648) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.239` - 2026-12-24

### Fixed

- **macOS Codex recovery.** When you reopen several panes, con gives the focused pane a head start and staggers Codex launches across windows. If workspace discovery times out during startup, con retries the same conversation once when safe. If the network stays unavailable, choose Resume Agent Session from the terminal menu after reconnecting. _(PR [#647](https://github.com/nowledge-co/con-terminal/pull/647) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.238` - 2026-12-24

### Added

- **macOS notifications.** Open Settings → General → Notifications to see your current alert style. Choose System Settings, then Persistent to keep terminal alerts visible until you dismiss them. If you haven’t set up notifications yet, you can request permission here. _(PR [#646](https://github.com/nowledge-co/con-terminal/pull/646) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.237` - 2026-12-22

### Fixed

- **Mobile terminal input.** Text being composed with an IME now follows the terminal colors and stays within the viewport. The Compose button has more breathing room. A dot on Terminal options indicates saved input you can review without taking up another row above the keyboard. Update the paired desktop to get these changes. _(PR [#645](https://github.com/nowledge-co/con-terminal/pull/645) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.236` - 2026-12-18

### Changed

- **Mobile terminal input.** Tap near the cursor or in the empty space after it to start typing. Ctrl, Esc, Tab, arrows and Return now appear above the keyboard by default. Tap the pencil to compose or dictate, then switch back without losing your draft. Update the paired desktop to get these changes. _(PR [#644](https://github.com/nowledge-co/con-terminal/pull/644) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.235` - 2026-12-18

### Fixed

- **Agent tabs.** Antigravity and other agents keep their icons while working, waiting for input, paused or reporting an error. A compact indicator shows the current status. _(PR [#643](https://github.com/nowledge-co/con-terminal/pull/643) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.234` - 2026-12-17

### Fixed

- **Mobile terminal images.** Paired phones and tablets can now display Kitty graphics, including inline PNG previews in terminal apps. Update the paired desktop to enable image rendering. Large images may still be missing after reconnecting if they exceed the snapshot budget. _(PR [#642](https://github.com/nowledge-co/con-terminal/pull/642) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.233` - 2026-12-17

### Changed

- **Mobile themes.** Compare terminal text and all 16 ANSI colors side by side in Settings → Appearance. Update your paired desktop to get the new previews. _(PR [#641](https://github.com/nowledge-co/con-terminal/pull/641) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Editor tabs.** Close buttons stay clickable in narrow panes. When a file has unsaved changes, the prompt shows its full path and lets you save, discard, or cancel. Closing a background file keeps your place in the current one. Terminal notifications leave the save prompt in focus. _(PR [#640](https://github.com/nowledge-co/con-terminal/pull/640) by [@adaiguoguo](https://github.com/adaiguoguo))_
- **Terminal notifications.** Click a notification to return to the terminal that sent it, even if it moved to another window or sits behind another terminal in a pane. Notifications from closed terminals are ignored. _(PR [#641](https://github.com/nowledge-co/con-terminal/pull/641) by [@wey-gu](https://github.com/wey-gu))_
- **New windows.** New Window uses your normal starting directory. New Tab still follows the focused terminal’s directory. _(PR [#641](https://github.com/nowledge-co/con-terminal/pull/641) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.231` - 2026-12-14

### Fixed

- **Tablets and unfolded phones.** The terminal edge now follows all four corners while scrolling or hiding Sessions. Faint lines between rows no longer appear when the terminal scales to fit. Update the paired desktop to see these changes. _(PR [#639](https://github.com/nowledge-co/con-terminal/pull/639) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.230` - 2026-12-14

### Fixed

- **Mobile terminal.** On tall phones, the terminal now uses more of the space below the last row and adjusts again when the keyboard closes. The desktop grid and font proportions stay unchanged. Update the paired desktop to receive this fix. _(PR [#638](https://github.com/nowledge-co/con-terminal/pull/638) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.229` - 2026-12-14

### Changed

- **Desktop tabs.** Hover over a split tab and click a pane in its preview to focus it directly. _(PR [#637](https://github.com/nowledge-co/con-terminal/pull/637) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Foldables and tablets.** Hiding Sessions now expands the terminal and keeps the sidebar toggle within reach. Update the paired desktop to receive this fix. _(PR [#637](https://github.com/nowledge-co/con-terminal/pull/637) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.228` - 2026-12-14

### Changed

- **iOS and Android.** Choose a desktop, pair a device or retry a connection with clearer controls in light and dark mode. You can return to the desktop list while connecting. _(PR [#636](https://github.com/nowledge-co/con-terminal/pull/636) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile terminal.** Sessions, Settings and pane previews now share the same sheet controls. Previews stay visible as the sheet closes, and dragging out of a sheet no longer dismisses it by accident. _(PR [#636](https://github.com/nowledge-co/con-terminal/pull/636) by [@wey-gu](https://github.com/wey-gu))_
- **README.** Find the terminal demo and mobile access instructions together. _(PR [#635](https://github.com/nowledge-co/con-terminal/pull/635) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.227` - 2026-12-12

### Fixed

- **Mobile connection recovery.** iOS and Android retry temporary network and tunnel errors while the connection screen is open. The existing pairing is kept. _(PR [#634](https://github.com/nowledge-co/con-terminal/pull/634) by [@wey-gu](https://github.com/wey-gu))_

### Added

- **Mobile Access diagnostics.** Check the public URL separately from the local service to tell whether the tunnel reaches con or requires Cloudflare Access sign-in. _(PR [#634](https://github.com/nowledge-co/con-terminal/pull/634) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.226` - 2026-12-11

### Added

- **Mobile theme previews.** Compare terminal palettes in Appearance and apply a theme directly from its preview. _(PR [#633](https://github.com/nowledge-co/con-terminal/pull/633) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Mobile Compose and dictation.** Multiline drafts use the full input width. Dictation can revise earlier words before Insert, and Return remains a separate action. _(PR [#633](https://github.com/nowledge-co/con-terminal/pull/633) by [@wey-gu](https://github.com/wey-gu))_
- **Public TestFlight delivery.** Distribution waits for the build to become available to the public group, resumes safely after temporary Apple API errors, and enables automatic tester notifications. _(PR [#633](https://github.com/nowledge-co/con-terminal/pull/633) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.225` - 2026-12-11

### Fixed

- **Mobile connection errors.** When the desktop is unavailable, iOS and Android show a native recovery screen with options to retry or return to Desktops. Your pairing is kept. _(PR [#632](https://github.com/nowledge-co/con-terminal/pull/632) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.224` - 2026-12-11

### Fixed

- **Mobile terminal reconnect.** Returning to the iOS app reconnects the open session in place. Pending input confirmation resumes with the same request identity, and the status and retry action fit narrow screens. _(PR [#631](https://github.com/nowledge-co/con-terminal/pull/631) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.223` - 2026-12-11

### Fixed

- **Mobile terminal menu.** All actions use aligned icons and labels on phones and tablets. Settings shows what to do if the desktop theme list is unavailable. _(PR [#630](https://github.com/nowledge-co/con-terminal/pull/630) by [@wey-gu](https://github.com/wey-gu))_

### Changed

- **Tablet layout and scrollback.** The terminal uses the same clean edge with the Sessions rail open or closed. The rail eases in and out, and the scrollback grip expands while dragging or using keyboard focus. _(PR [#630](https://github.com/nowledge-co/con-terminal/pull/630) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.222` - 2026-12-10

### Added

- **Test Model in Settings.** Check the active model, suggestions model, or provider default with a short request using the values currently in the form. The result appears in place, and API keys are hidden by default. _(PR [#629](https://github.com/nowledge-co/con-terminal/pull/629) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile terminal themes.** Choose from the built-in desktop themes in mobile Settings. _(PR [#629](https://github.com/nowledge-co/con-terminal/pull/629) by [@wey-gu](https://github.com/wey-gu))_

### Changed

- **Mobile terminal.** The terminal reaches the bottom display edge. Drag the floating history thumb to preview nearby lines, or use the centered Back to Live action to return to the prompt. _(PR [#629](https://github.com/nowledge-co/con-terminal/pull/629) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile navigation.** Settings opens from the bottom on phones. Opening a desktop shows one connecting view, and browsing Sessions keeps an open terminal connected. _(PR [#629](https://github.com/nowledge-co/con-terminal/pull/629) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.221` - 2026-12-10

### Changed

- **Mobile terminal layout.** In short landscape, the terminal reaches the rounded display edges while fixed controls stay clear of the camera and gesture areas. The keyboard can reclaim the bottom inset it already covers, the title has room to breathe, and active toolbar buttons use a neutral surface. _(PR [#628](https://github.com/nowledge-co/con-terminal/pull/628) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.220` - 2026-12-10

### Fixed

- **Mobile pairing.** Regular use renews device approval. iOS can restore its local credential when the web cookie is missing, and a temporary connection or sign-in problem no longer automatically sends you to pairing. _(PR [#627](https://github.com/nowledge-co/con-terminal/pull/627) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile terminal.** A quick one-finger swipe covers more ground, shell history glides briefly, and the terminal keeps the page in place at its edges. Terminal options share aligned icons and a neutral focus treatment. _(PR [#627](https://github.com/nowledge-co/con-terminal/pull/627) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.219` - 2026-12-09

### Fixed

- **Mobile terminal gestures.** Scroll with one or two fingers without opening the keyboard. A slim, draggable thumb shows shell history and fades after use. Tap the live input line to type, and use the centered Return control to send a newline. _(PR [#626](https://github.com/nowledge-co/con-terminal/pull/626) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile connection.** First connection shows a centered status and a retry when needed. Reconnecting to an open terminal keeps the last frame in view. _(PR [#626](https://github.com/nowledge-co/con-terminal/pull/626) by [@wey-gu](https://github.com/wey-gu))_

### Changed

- **Mobile Desktops and Android updates.** The desktop picker has a compact layout on both platforms. Android shows new updates when you return to the app, with manual checks in Settings and Desktops. These changes first shipped in mobile build 218. _(PR [#625](https://github.com/nowledge-co/con-terminal/pull/625) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.217` - 2026-12-09

### Fixed

- **Mobile TUI scrolling.** Use two fingers or a trackpad to scroll inside terminal programs that handle mouse input. Shell history still scrolls locally, and the gesture keeps the keyboard closed. _(PR [#624](https://github.com/nowledge-co/con-terminal/pull/624) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.216` - 2026-12-09

### Changed

- **Mobile terminal.** Start restoring the Ghostty terminal while fonts load, and reduce the work needed to redraw active terminal programs. _(PR [#623](https://github.com/nowledge-co/con-terminal/pull/623) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile Settings.** Appearance, keyboard and device settings have clearer grouping, consistent controls and a layout that adapts to narrow screens. _(PR [#623](https://github.com/nowledge-co/con-terminal/pull/623) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Mobile fonts and reconnection.** Program icons stay stable while OpenMono loads. Returning to a terminal keeps the last frame visible while it catches up, and network recovery skips the retry delay. On iOS, con retries once if the system stops the web renderer. _(PR [#623](https://github.com/nowledge-co/con-terminal/pull/623) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.215` - 2026-12-09

### Changed

- **Mobile terminal and Sessions.** Keyboard, Return, and pane controls share the same compact toolbar. The text composer has a clearer edge and long path titles show the directory name first. _(PR [#622](https://github.com/nowledge-co/con-terminal/pull/622) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Android pairing and Pixel Fold.** The pairing screen is more compact, with one clear scan action and a link field beside Connect. The terminal avoids extra space under the status bar on the cover and unfolded displays. _(PR [#622](https://github.com/nowledge-co/con-terminal/pull/622) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.214` - 2026-12-09

### Changed

- **Mobile Sessions.** Wide iPad and unfolded phones can show or hide the Sessions sidebar with one icon. Long path titles show the directory name first, and the list uses quieter card surfaces and icon navigation. _(PR [#620](https://github.com/nowledge-co/con-terminal/pull/620) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Mobile terminal input.** Tap live output to open the keyboard and request control. A Return button next to Done sends the key without dismissing the keyboard. _(PR [#620](https://github.com/nowledge-co/con-terminal/pull/620) by [@wey-gu](https://github.com/wey-gu))_
- **TestFlight distribution.** Retry Public Beta assignment when App Store Connect is still making a newly processed build available to the group. _(PR [#619](https://github.com/nowledge-co/con-terminal/pull/619) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile launch and layout.** Reopening a session follows device appearance from the first screen, loads the terminal engine sooner, and reuses it when possible. The iPad and foldable toolbar keeps primary actions together, and the input editor follows the terminal edges. _(PR [#621](https://github.com/nowledge-co/con-terminal/pull/621) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.213` - 2026-12-08

### Fixed

- **Mobile pairing.** New workspace pairings stay valid for 30 days, so you can return the next day without pairing again. Pair once after upgrading to replace an older approval. _(PR [#617](https://github.com/nowledge-co/con-terminal/pull/617) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.212` - 2026-12-07

### Changed

- **Mobile terminals.** Tap the terminal to type and send Return directly. The editor and shortcut strip are available on demand, leaving more room for the terminal. _(PR [#615](https://github.com/nowledge-co/con-terminal/pull/615) by [@wey-gu](https://github.com/wey-gu))_
- **iOS and Android.** The native apps ship OpenMono Nerd, program icons and illustrations in the installation package. On iOS, local asset loading requires a compatible desktop version. _(PR [#615](https://github.com/nowledge-co/con-terminal/pull/615) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **iPad and remote typing.** The selected pane fills the available terminal area, with previews one tap away. Key presses can reach the desktop while earlier ones are still awaiting confirmation. _(PR [#615](https://github.com/nowledge-co/con-terminal/pull/615) by [@wey-gu](https://github.com/wey-gu))_
- **macOS release packaging.** Detach the verification disk image before removing its mount directory. _(PR [#616](https://github.com/nowledge-co/con-terminal/pull/616) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.210` - 2026-12-07

### Added

- **Terminal icons.** Antigravity CLI has its official icon. SSH tabs and panes can show the remote program when its title or screen identifies it. _(PR [#614](https://github.com/nowledge-co/con-terminal/pull/614) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

- **Mobile distribution.** Desktop beta publication can again sign and distribute the Android companion and submit the iOS companion to TestFlight Public Beta. _(PR [#614](https://github.com/nowledge-co/con-terminal/pull/614) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.209` - 2026-12-07

### Added

- **iOS.** Forget a saved desktop from Desktops and stop opening its alerts on this phone. _(PR [#610](https://github.com/nowledge-co/con-terminal/pull/610) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile terminals.** Use the separate Return button to submit input to a TUI. Short drafts stay on one line, and longer drafts expand above the input controls. _(PR [#610](https://github.com/nowledge-co/con-terminal/pull/610) by [@wey-gu](https://github.com/wey-gu))_

### Changed

- **Mobile distribution.** Desktop beta releases now start Android updater publication and public TestFlight submission automatically. _(PR [#609](https://github.com/nowledge-co/con-terminal/pull/609) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile terminals.** Tap Type or the live input line to open the keyboard and request control in one step. Drag with two fingers to read terminal scrollback. _(PR [#611](https://github.com/nowledge-co/con-terminal/pull/611) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.206` - 2026-12-06

### Fixed

- **Windows and Linux.** Restore desktop and Flatpak builds after the sidebar hover card change. _(PR [#608](https://github.com/nowledge-co/con-terminal/pull/608) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.205` - 2026-12-06

### Changed

- **Desktop.** Sidebar selection, tab details and Settings use quieter theme-relative colours. On macOS, a subtle change in the surrounding window material defines the terminal edge. _(PR [#601](https://github.com/nowledge-co/con-terminal/pull/601) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile.** The Sessions toolbar floats above the list. The Mobile Access guide now illustrates the same terminal on desktop and phone. _(PR [#600](https://github.com/nowledge-co/con-terminal/pull/600) by [@wey-gu](https://github.com/wey-gu))_ _(PR [#601](https://github.com/nowledge-co/con-terminal/pull/601) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.204` - 2026-12-06

### Fixed

- **Windows.** Restore Windows builds after an Apple icon resource used a reserved Windows filename. _(PR [#599](https://github.com/nowledge-co/con-terminal/pull/599) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.203` - 2026-12-06

### Changed

- **Pairing.** Scan the desktop invitation within ten minutes. If it expires, choose **New invitation** in the same window to keep your selected permissions. View and control is the default, with a matching code to approve on the desktop. _(PR [#598](https://github.com/nowledge-co/con-terminal/pull/598) by [@wey-gu](https://github.com/wey-gu))_
- **Android.** Scan the pairing QR inside con. The terminal now extends into the gesture area, while input controls stay clear of the keyboard and navigation bar. _(PR [#598](https://github.com/nowledge-co/con-terminal/pull/598) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile terminals.** Connection status, Take control and typing actions are easier to distinguish on narrow screens. _(PR [#598](https://github.com/nowledge-co/con-terminal/pull/598) by [@wey-gu](https://github.com/wey-gu))_
- **App icons.** The default raccoon has layered artwork on Apple devices, an adaptive Android launcher icon and matching desktop and web editions. _(PR [#598](https://github.com/nowledge-co/con-terminal/pull/598) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.202` - 2026-12-06

### Changed

- **macOS.** Spread or pinch two fingers over a terminal to adjust its text size independently of keyboard focus. _(PR [#597](https://github.com/nowledge-co/con-terminal/pull/597) by [@wey-gu](https://github.com/wey-gu))_
- **Panes.** A single surface or file reads as a pane title. When several share a pane, a theme-tinted capsule marks the selected tab. _(PR [#597](https://github.com/nowledge-co/con-terminal/pull/597) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile.** The updated iOS and Android companions open terminals in their own window. After upgrading, pair again if prompted. Android browser notifications remain available from Desktops. _(PR [#597](https://github.com/nowledge-co/con-terminal/pull/597) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.201` - 2026-12-06

### Changed

- **Appearance.** The window, sidebar gradient, tab details and Settings now follow your terminal palette, including tinted dark themes. _(PR [#596](https://github.com/nowledge-co/con-terminal/pull/596) by [@wey-gu](https://github.com/wey-gu))_
- **Settings.** Browse inset navigation with keyboard focus, see Save changes when you edit, and copy an illustrated phone setup prompt. About brings the version, build channel and project links together. _(PR [#596](https://github.com/nowledge-co/con-terminal/pull/596) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.200` - 2026-12-06

### Changed

- **Phone pairing.** Desktop and browser invitations emphasize the next action and keep alternative actions in plain text. Keyboard focus follows each action visibly, including in the browser’s high-contrast mode. _(PR [#595](https://github.com/nowledge-co/con-terminal/pull/595) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.199` - 2026-12-05

### Changed

- **Mobile Access.** Pair from the title bar or the new Mobile settings page. Choose view or control access for a browser, or scan a separate iOS or Android download code to get the native companion. _(PR [#594](https://github.com/nowledge-co/con-terminal/pull/594) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.198` - 2026-12-05

### Changed

- **Phone pairing.** Follow the invitation from your computer to your phone, compare the six digits, and approve the requested access. The phone guides keyboard and screen-reader focus through confirmation and lets you cancel a pending invitation on both devices. _(PR [#593](https://github.com/nowledge-co/con-terminal/pull/593) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile setup.** Choose view-only or control access in Settings. Copy the one-time setup prompt for your agent, or follow the guide for a temporary tunnel without a domain. _(PR [#592](https://github.com/nowledge-co/con-terminal/pull/592) by [@wey-gu](https://github.com/wey-gu))_
- **iOS testing.** The native companion now has a public TestFlight group. Safari pairing is available while Apple reviews an external build. _(PR [#591](https://github.com/nowledge-co/con-terminal/pull/591) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.197` - 2026-12-05

### Added

- **Android and iOS.** Install the Android companion to pair with your desktop and receive signed APK updates from GitHub Releases. The iOS companion adds QR pairing for internal TestFlight testers. _(PR [#587](https://github.com/nowledge-co/con-terminal/pull/587) by [@wey-gu](https://github.com/wey-gu))_
- **Split panes.** Use directional shortcuts to focus a neighboring pane or move its divider. All eight bindings are configurable in Settings → Keys. _(PR [#588](https://github.com/nowledge-co/con-terminal/pull/588) by [@wey-gu](https://github.com/wey-gu))_
- **Mobile downloads.** Find Android downloads, iPhone access options and pairing instructions in the README and install guide. _(PR [#589](https://github.com/nowledge-co/con-terminal/pull/589) by [@wey-gu](https://github.com/wey-gu))_
- **iOS alerts.** A paired iPhone can receive terminal attention and completion notifications. Tap an alert to reopen the surface. Revoke the device on the desktop to stop delivery. _(PR [#590](https://github.com/nowledge-co/con-terminal/pull/590) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.196` - 2026-12-05

### Added

- **Mobile Access.** Pair a phone or tablet through a Cloudflare Tunnel to read live terminal output and preview panes. With a control pairing you can enter text, attach an image, open a tab, or split a pane. _(PR [#586](https://github.com/nowledge-co/con-terminal/pull/586) by [@wey-gu](https://github.com/wey-gu))_

### Changed

- **Agent.** The built-in agent now uses Rig 0.41. _(PR [#585](https://github.com/nowledge-co/con-terminal/pull/585) by [@wey-gu](https://github.com/wey-gu))_
- **Updates.** Refreshed Sparkle on macOS and the portable updater dependencies on Windows and Linux. _(PR [#584](https://github.com/nowledge-co/con-terminal/pull/584) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.195` - 2026-12-03

### Added

**Terminal**

- Select the bundled OpenMono Nerd font in Appearance without installing it into the OS. It includes regular, bold, italic, and bold italic, with single-cell Nerd Font icons. _(PR [#583](https://github.com/nowledge-co/con-terminal/pull/583) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.194` - 2026-11-29

### Fixed

**Panes**

- Drag the empty space after the terminal tabs to rearrange the whole pane. The preview identifies the stack being moved. _(PR [#581](https://github.com/nowledge-co/con-terminal/pull/581) by [@wey-gu](https://github.com/wey-gu))_
- Close inactive terminal and file tabs directly and keep the next close button under the pointer for consecutive clicks. Terminal tabs now support middle-click close. _(PR [#581](https://github.com/nowledge-co/con-terminal/pull/581) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.193` - 2026-11-27

### Fixed

**Panes**

- Unnamed terminals in a pane stack now show their program title or working directory. Explicit names take precedence. _(PR [#580](https://github.com/nowledge-co/con-terminal/pull/580) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.192` - 2026-11-27

### Added

**CLI**

- Creation commands report whether focus moved. Use `panes create --title` to name the first terminal in a pane. _(PR [#579](https://github.com/nowledge-co/con-terminal/pull/579) by [@wey-gu](https://github.com/wey-gu))_
- Add `--wait` to pane creation, surface creation, and splits to wait for a live PTY in one call. A timeout keeps the created IDs available for follow-up. _(PR [#579](https://github.com/nowledge-co/con-terminal/pull/579) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.191` - 2026-11-27

### Added

**CLI**

- Create tabs, panes and stacked terminals in the background. Use an owner label and the returned surface ID to clean up finished workers. _(PR [#578](https://github.com/nowledge-co/con-terminal/pull/578) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**CLI**

- `panes exec` exits successfully only when the terminal reports a zero exit code. JSON output still carries the command result. A command accidentally passed as one argument gets a hint when the shell cannot find it. _(PR [#578](https://github.com/nowledge-co/con-terminal/pull/578) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Panes**

- New terminals show `starting` while their PTY initializes. Creation returns the surface ID and a command to wait for it. _(PR [#577](https://github.com/nowledge-co/con-terminal/pull/577) by [@wey-gu](https://github.com/wey-gu))_
- Keep the active terminal’s explicit title when a program changes its title, with manually named tabs taking precedence. _(PR [#578](https://github.com/nowledge-co/con-terminal/pull/578) by [@wey-gu](https://github.com/wey-gu))_

**macOS**

- Keep the original Codex conversation linked to its terminal after `/recap`, so restarting con can still restore it. _(PR [#576](https://github.com/nowledge-co/con-terminal/pull/576) by [@adaiguoguo](https://github.com/adaiguoguo))_

## `v0.1.0-beta.190` - 2026-11-26

### Added

**Terminal**

- Programs that report a resume command through OSC 7577 can save it across a restart. Open **Review Program Resume…** in the terminal’s command palette to inspect its executable, directory and arguments before resuming. _(PR [#574](https://github.com/nowledge-co/con-terminal/pull/574) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.189` - 2026-11-26

### Fixed

**Terminal**

- Upgrade to libghostty-vt 1.0.2. Mouse-tracking TUIs on Windows and Linux
  receive fewer redundant motion events during redraws. The shared terminal
  engine also preserves soft wraps and prompt markers when rows move, and
  keeps Kitty images visible while their replacements arrive.
  _(PR [#571](https://github.com/nowledge-co/con-terminal/pull/571) by [@wey-gu](https://github.com/wey-gu))_

**macOS**

- Restore Codex conversations by their saved session ID when Codex omits the transcript path. Claude Code recovery now preserves the original configuration selection, including the API-key approval associated with it.
  _(PR [#570](https://github.com/nowledge-co/con-terminal/pull/570) by [@adaiguoguo](https://github.com/adaiguoguo))_

- Fix upload of signed macOS release packages when bundled themes contain
  characters unsupported by GitHub Actions artifact storage.
  _(PR [#572](https://github.com/nowledge-co/con-terminal/pull/572) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.186` - 2026-11-19

### Fixed

**macOS**

- Restore linked Codex and Claude Code sessions from all open windows after
  quitting con. Their tabs reopen together, preserving panes, stacked terminals
  and the original conversations.
  _(PR [#569](https://github.com/nowledge-co/con-terminal/pull/569) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.185` - 2026-11-18

### Fixed

**Files**

- Scale file and folder names with the UI font size so the file tree matches
  the Files and Search headings.
  _(PR [#567](https://github.com/nowledge-co/con-terminal/pull/567) by [@adaiguoguo](https://github.com/adaiguoguo))_

### Changed

**Tabs**

- Move horizontal tab icons closer to the left curve, with matching placement
  for unread indicators and drag previews.
  _(PR [#568](https://github.com/nowledge-co/con-terminal/pull/568) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.183` - 2026-11-17

### Fixed

**Updates**

- Add a persistent **Automatically Check for Updates** switch in Settings →
  General → Updates. Turning it off stops background checks while keeping
  manual checks available. Show the actual checking preference instead of the
  ambiguous “Auto-update enabled” status.
  _(PR [#565](https://github.com/nowledge-co/con-terminal/pull/565) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**Updates**

- Require an explicit installation decision for each con-managed release.
  macOS no longer offers silent automatic downloading or installation; portable
  updates retain separate download and restart actions. Package-managed
  installations continue using their original update mechanism.
  _(PR [#565](https://github.com/nowledge-co/con-terminal/pull/565) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.182` - 2026-11-17

### Changed

**Tabs**

- Clarify hover details with shared project metadata, compact working-directory
  paths and per-pane layout previews that distinguish same-named terminals.
  Keep the focused pane visible through a quiet highlight and retain directory
  information for single-pane tabs too.
  _(PR [#564](https://github.com/nowledge-co/con-terminal/pull/564) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.181` - 2026-11-16

### Fixed

**Settings**

- Keep shortcut descriptions readable beside their keycaps instead of wrapping
  one character per line. Refresh section transitions on every animation frame
  and use a brief fade with gentle settling.
  _(PR [#563](https://github.com/nowledge-co/con-terminal/pull/563) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**Interface**

- Refine configuration and dialog actions with lighter theme-accent primary
  buttons and neutral secondary actions. Keep unread markers smaller, inset
  against their tab identity, and animate their opacity without size changes.
  _(PR [#563](https://github.com/nowledge-co/con-terminal/pull/563) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.180` - 2026-11-16

### Changed

**Settings and dialogs**

- Soften settings section changes with brief content and selection transitions,
  keep the floating settings frame steady, and make navigation keyboard
  accessible. Respect Reduce Motion and preserve unsaved edits across sections.
  _(PR [#562](https://github.com/nowledge-co/con-terminal/pull/562) by [@wey-gu](https://github.com/wey-gu))_
- Give common con-authored dialogs consistent button spacing, rounding and
  action hierarchy, including setup, configuration recovery/import, handoff,
  agent-close confirmations and the unsaved-settings prompt.
  _(PR [#562](https://github.com/nowledge-co/con-terminal/pull/562) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.179` - 2026-11-16

### Fixed

**File browser**

- Show dotfiles and dot-directories, including `.gitignore` and `.venv`,
  using the existing directory-first sorting, lazy expansion and automatic
  refresh behavior.
  _(PR [#560](https://github.com/nowledge-co/con-terminal/pull/560) by [@SleepyChaos](https://github.com/SleepyChaos))_

**Windows builds**

- Restore the compatible Cargo build layout for Windows CI and release builds;
  Cargo 1.100's package-name directory collides with Windows' reserved `CON` name.
  _(PR [#561](https://github.com/nowledge-co/con-terminal/pull/561) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.178` - 2026-11-16

### Changed

**Compact vertical tabs**

- Give activity indicators more breathing room: single icons retain a quieter
  surrounding ring, while stacked icons use a small wave centered below the
  artwork. Keep identities stationary as activity changes.
  _(PR [#559](https://github.com/nowledge-co/con-terminal/pull/559) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.177` - 2026-11-11

### Added

**macOS**

- Open a folder in a new con window from the Dock or with
  `open -a "con Beta" "/path/to/project"`. The shell starts in that folder,
  including paths with spaces or non-ASCII characters. This also lets Ducter
  offer con in its terminal picker.
  _(PR [#558](https://github.com/nowledge-co/con-terminal/pull/558) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.176` - 2026-11-10

### Fixed

**Tabs and panes**

- Keep valid tab-to-pane drops from being silently discarded when a terminal
  receives the final mouse release. Resolve the destination from the release
  position, including single-pane layouts, while preserving cancellation,
  tab reordering and the separate new-window drop target.
  _(PR [#556](https://github.com/nowledge-co/con-terminal/pull/556) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.175` - 2026-11-08

### Fixed

**File editor**

- Restore CJK input-method composition and candidate selection in file editor
  panes. Keep the caret, selection and candidate window aligned with shaped
  text, including emoji and horizontally scrolled CJK lines. Undo a completed
  composition in one step and clear composition state when leaving the editor.
  _(PR [#555](https://github.com/nowledge-co/con-terminal/pull/555) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.174` - 2026-11-08

### Added

**Updates**

- Read the offered version’s changes before deciding to upgrade. macOS shows
  release notes in its native update prompt; Windows and Linux show a compact
  changelog alongside download, cancel and skip controls.
  _(PR [#554](https://github.com/nowledge-co/con-terminal/pull/554) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**Windows, Linux**

- Download and verify updates while continuing to work, then restart when ready.
  Recognized per-user installations update the app and companion CLI together
  with signature verification, backups and rollback, without launching an
  installer console. Package-managed and custom installations retain their
  original update method. Restart closes running terminals and agents; existing
  session recovery settings apply.
  _(PR [#554](https://github.com/nowledge-co/con-terminal/pull/554) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.173` - 2026-11-08

### Fixed

**Agent privacy**

- Asking the built-in agent no longer implicitly reads AGENTS.md, collects Git
  changes, or scans the current directory. Missing provider credentials are
  reported before automatic context queries, and disabling automatic context
  now excludes terminal context from new requests.
  _(PR [#553](https://github.com/nowledge-co/con-terminal/pull/553) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**File access**

- Reading, listing, and searching local files now ask for approval by default,
  with the effective filesystem scope shown in the request. Existing explicit
  auto-approval preferences remain honored.
  _(PR [#553](https://github.com/nowledge-co/con-terminal/pull/553) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.172` - 2026-11-08

### Fixed

**macOS — shell history**

- Opening many zsh panes together no longer prints history-recovery errors for
  ordinary lock contention. Busy recovery or native history writers defer safely
  and retry on later terminal starts. Already-recovered records no longer lock
  or scan the user's history; original files and private backups are retained.
  _(PR [#552](https://github.com/nowledge-co/con-terminal/pull/552) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**Developer experience**

- Documentation, changelog and workflow-only edits use lightweight validation
  instead of compiling the application. Superseded read-only checks cancel
  automatically; source changes and release tags retain their required checks.
  _(PR [#550](https://github.com/nowledge-co/con-terminal/pull/550) and [#551](https://github.com/nowledge-co/con-terminal/pull/551) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.171` - 2026-11-07

### Changed

**Terminal**

- Update the shared Ghostty source to the libghostty-vt 1.0.0 baseline. Preserve
  native program-status reporting and adapt portable selection copying, search,
  input, styles, Unicode and Kitty image access to the stable C API.
  _(PR [#549](https://github.com/nowledge-co/con-terminal/pull/549) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.170` - 2026-11-03

### Added

**Tabs and panes**

- Drag tabs into pane layouts, drag panes back into tabs, and move either to a
  new window without restarting their terminals. Split/insertion previews and a
  drag-only New window target show the destination. Whole layouts and hidden
  stacked terminals move together; native session reports and the control socket
  keep working after the original window closes.
  _(PR [#546](https://github.com/nowledge-co/con-terminal/pull/546) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**Input bar**

- Smart, Shell and Agent mode icons fill their controls with clearer optical
  sizing. Subtle hover/pressed feedback stays visible above the artwork without
  changing input alignment or focus behavior.
  _(PR [#545](https://github.com/nowledge-co/con-terminal/pull/545) by [@frostming](https://github.com/frostming); follow-up in PR [#547](https://github.com/nowledge-co/con-terminal/pull/547) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Window transfers**

- Drag a tab or pane directly outside its window and release to detach it.
  macOS shows a quiet pointer-following preview; Escape cancels, and returning
  inside restores ordinary drop targets. Fast drops onto New window also work before the
  target paints, and detached sessions retain their live terminals.
  _(PR [#547](https://github.com/nowledge-co/con-terminal/pull/547) by [@wey-gu](https://github.com/wey-gu))_

**Panes**

- Preserve surface order, the selected terminal and pane history when promoting
  a pane to a tab. Surface labels can drag their containing pane even when they
  fill its title bar; fast drops resolve the destination at release.
  _(PR [#546](https://github.com/nowledge-co/con-terminal/pull/546) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.169` - 2026-11-02

### Added

**Agent sessions**

- Confirm before closing tabs, panes or stacked terminals with open agents,
  including idle native sessions. See the affected agents before proceeding;
  Keep Open, Escape and the initial Enter action preserve them. Bulk tab closes
  use one confirmation and leave every target intact until approved.
  _(PR [#544](https://github.com/nowledge-co/con-terminal/pull/544) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**CLI — compatibility**

- `tabs.close` and `surfaces.close` now reject open agent sessions and pending
  confirmations. Confirm termination through con's visible close action.
  Structural and focus changes are held while confirmation is open; state
  queries remain available.
  _(PR [#544](https://github.com/nowledge-co/con-terminal/pull/544) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.168` - 2026-10-31

### Fixed

**macOS**

- Restore the normal zsh history path after beta.167 redirected it into con's
  private shell bridge. On the first new zsh after updating, automatically
  recover misplaced commands into the final user-selected history file, with
  private backups, duplicate protection and native history locking. Preserve
  existing history and explicit agent auto-resume preferences.
  _(PR [#543](https://github.com/nowledge-co/con-terminal/pull/543) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.167` - 2026-10-31

### Changed

**macOS**

- Resume linked native agent conversations by default, preserving explicit off
  preferences. Ordinary Codex and Claude Code launches in zsh now link through
  session-local integration without editing native profiles, settings or shell
  startup files; native policy and trust prompts remain intact.
  _(PR [#542](https://github.com/nowledge-co/con-terminal/pull/542) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Tabs**

- Give horizontal tabs the same live hover details as vertical tabs, with
  consistent hierarchy, wrapped paths, per-pane information and session recovery
  status. Open cards follow their original tab when tabs are reordered.
  _(PR [#542](https://github.com/nowledge-co/con-terminal/pull/542) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.166` - 2026-10-31

### Added

**Agent workflows**

- Coordinate coding agents with the installable `con-terminal` skill, documented
  worker workflows, and fresh per-surface OSC 7501 status observations and waits.
  _(PR [#541](https://github.com/nowledge-co/con-terminal/pull/541) by [@wey-gu](https://github.com/wey-gu))_

**macOS**

- Resume explicitly linked Claude Code, Codex, Cursor, Qwen and Copilot conversations after restarting
  con, with manual surface actions and an optional automatic recovery setting.
  Native integrations are required; Codex needs only one-time setup before ordinary
  `codex` launches in con. Background process hosting is not included.
  _(PR [#541](https://github.com/nowledge-co/con-terminal/pull/541) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**Agent Handoff**

- Refine the handoff window's grouping and text hierarchy, with clearer empty
  states, compact session identifiers, and a check-again action.
  _(PR [#541](https://github.com/nowledge-co/con-terminal/pull/541) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.165` - 2026-10-30

### Fixed

**macOS**

- Keep native terminal geometry and the matching UI scene in the same presentation
  transaction, eliminating backdrop strips during left-sidebar (Cmd+B) and agent-panel
  (Cmd+L) animations while preserving terminal glass and animation timing.
  _(PR [#540](https://github.com/nowledge-co/con-terminal/pull/540) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.164` - 2026-10-30

### Changed

**Sidebar**

- Animate Files/Search reveal and tool switching, align the file-tree root with
  navigation, and retain tree expansion, scroll position and search queries.
  _(PR [#539](https://github.com/nowledge-co/con-terminal/pull/539) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**macOS**

- Refresh native terminal clipping in the same frame as sidebar geometry changes,
  preventing stale canvas masks from exposing the backdrop at moving pane edges.
  _(PR [#539](https://github.com/nowledge-co/con-terminal/pull/539) by [@wey-gu](https://github.com/wey-gu))_

**Sidebar**

- Dismiss outgoing file-copy menus and move focus off hidden search inputs when
  switching tools or returning to tabs.
  _(PR [#539](https://github.com/nowledge-co/con-terminal/pull/539) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.163` - 2026-10-30

### Added

**File tree**

- Copy the full path or final name of a file or directory from its row's context
  menu, including filesystem roots.
  _(PR [#537](https://github.com/nowledge-co/con-terminal/pull/537) by [@chenweil](https://github.com/chenweil))_

### Changed

**Pane tabs and menus**

- Give file and terminal-surface tabs consistent sizing, lighter selection fills
  and circular close controls. Hover stays quieter than selection in both themes.
  _(PR [#537](https://github.com/nowledge-co/con-terminal/pull/537) by [@chenweil](https://github.com/chenweil))_
- Refine file-copy menu typography and use a quiet surface without the default
  outline or shadow, retaining keyboard navigation and focus restoration.
  _(PR [#537](https://github.com/nowledge-co/con-terminal/pull/537) by [@chenweil](https://github.com/chenweil))_

## `v0.1.0-beta.162` - 2026-10-30

### Changed

**Tabs**

- Reveal compact vertical-tab names and navigation actions on hover without
  resizing terminal panes or moving tab/control baselines. Drag a pinned
  navigator past its minimum width to return to compact mode.
  _(PR [#538](https://github.com/nowledge-co/con-terminal/pull/538) by [@wey-gu](https://github.com/wey-gu))_
- Balance vertical navigation spacing, use clearer navigation icons, and refine
  hover feedback and the preview's connection to the titlebar. Pinning a hover
  preview animates icons into the full layout, including reversals and Reduce Motion.
  _(PR [#538](https://github.com/nowledge-co/con-terminal/pull/538) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Agent identity**

- Use Claude's starburst for Claude Code across horizontal/vertical tabs and
  multi-pane icon groups, instead of Anthropic's corporate mark.
  _(PR [#538](https://github.com/nowledge-co/con-terminal/pull/538) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.161` - 2026-10-29

### Changed

**Terminal**

- Update the embedded terminal engine to Ghostty 1.4.0 while preserving con's
  program-status reporting. Source builds now require Zig 0.17.0.
  _(PR [#532](https://github.com/nowledge-co/con-terminal/pull/532) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Terminal security**

- Include upstream terminal-core security fixes and route macOS clipboard/drop
  text through protected paste handling. Rejected unsafe paste retains the
  completed-program notification.
  _(PR [#532](https://github.com/nowledge-co/con-terminal/pull/532) by [@wey-gu](https://github.com/wey-gu))_

**Builds**

- Correct dependency-cache reuse with Zig 0.17.0 across native builds.
  _(PR [#532](https://github.com/nowledge-co/con-terminal/pull/532) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.160` - 2026-10-27

### Changed

**Tabs**

- Refine vertical-tab hover cards with application, activity and directory
  details for each pane, including split tabs, while keeping the sidebar compact.
  _(PR [#525](https://github.com/nowledge-co/con-terminal/pull/525) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Skill completion**

- Restore reachable skill candidates in both the bottom command bar and inline
  agent input. Long descriptions stay compact; keyboard navigation, wheel
  scrolling and scrollbar dragging reach the full list. Choosing a skill keeps
  input focus and inserts the command without submitting it.
  _(PR [#525](https://github.com/nowledge-co/con-terminal/pull/525) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.159` - 2026-10-26

### Changed

**Agent panel**

- Refine transcript spacing, prose typography and activity alignment. Expanded
  reasoning and tool details use quieter hover feedback, and message actions
  remain reachable when moving the pointer from a bubble to its toolbar.
  _(PR [#524](https://github.com/nowledge-co/con-terminal/pull/524) by [@wey-gu](https://github.com/wey-gu))_
- Replace the Latest control with a keyboard-accessible button that returns to
  the newest message and resumes following output. Remove duplicate progress
  feedback while the current activity already shows the agent's work.
  _(PR [#524](https://github.com/nowledge-co/con-terminal/pull/524) by [@wey-gu](https://github.com/wey-gu))_

**Application**

- Use lowercase con throughout application copy. About now links to
  con.nowledge.co and GitHub, and credits the con community alongside the
  existing company copyright.
  _(PR [#524](https://github.com/nowledge-co/con-terminal/pull/524) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.158` - 2026-10-26

### Fixed

**macOS workspace chrome**

- Clean horizontal workspaces with one tab, one pane and both sidebars hidden
  reclaim the original 4pt of titlebar space. Controls follow the caption height;
  horizontal multi-tab, split-pane and vertical navigation layouts retain their
  current spacing.
  _(PR [#522](https://github.com/nowledge-co/con-terminal/pull/522) by [@wey-gu](https://github.com/wey-gu))_
- Preserve visible terminal and input-bar corner coverage when other corners
  shrink below one physical pixel during sidebar transitions, preventing the
  brief backdrop flash near the end of the animation.
  _(PR [#522](https://github.com/nowledge-co/con-terminal/pull/522) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.157` - 2026-10-25

### Fixed

**Tabs**

- Completed TUIs keep their application icons and multi-pane icon stacks. A
  consistent notification dot marks finished work across horizontal, vertical
  and compact tabs, with gentle appearance and dismissal transitions that
  respect Reduce Motion. Switching tabs or layouts preserves the completion
  hint until input is sent to its terminal.
  _(PR [#520](https://github.com/nowledge-co/con-terminal/pull/520) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.156` - 2026-10-24

### Fixed

**Tabs**

- Long paths in the horizontal All tabs menu stay inside each row, with middle
  ellipsis preserving both ends. Icons and selection marks stay aligned, and
  the menu adapts to narrow windows and larger UI fonts. Hover details retain
  the full name.
  _(PR [#518](https://github.com/nowledge-co/con-terminal/pull/518) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.155` - 2026-10-24

### Added

**AI providers**

- Connect to Magpie's local or remote gateway, discover its model and group IDs,
  and keep Con's tool approval flow. Magpie uses its official icon, and provider
  marks are consistent between Settings and the agent panel.
  _(PR [#517](https://github.com/nowledge-co/con-terminal/pull/517) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**Models**

- Refresh provider catalogs from Settings. New releases appear before older
  large-context models; MiniMax regional catalogs are combined, and offline
  suggestions include MiniMax M3.1 Flash and Claude 5.5.
  _(PR [#517](https://github.com/nowledge-co/con-terminal/pull/517) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Input**

- Slash skills respond to Tab and arrow keys, scroll the selected match into
  view, and close completion after inserting the skill name so Enter can submit.
  Skills arriving after a background scan appear without further typing.
  _(PR [#517](https://github.com/nowledge-co/con-terminal/pull/517) by [@wey-gu](https://github.com/wey-gu))_

**Workspace**

- Multi-app tab identities stack behind a whole primary icon, with rear cards
  revealed to its right and fine contours separating the layers. The gap below
  the selected horizontal tab now matches the 5pt outer inset and pane gutters,
  without double-painting a dark seam along the titlebar.
  _(PR [#517](https://github.com/nowledge-co/con-terminal/pull/517) by [@wey-gu](https://github.com/wey-gu))_

- Resize the expanded Sessions sidebar as well as Files/Search. Both sidebar
  dividers use short grips centred between surfaces, with wider transparent
  drag targets and width limits that preserve terminal space. Pressing a grip
  keeps this feedback instead of drawing the old full-height stripe.
  _(PR [#517](https://github.com/nowledge-co/con-terminal/pull/517) by [@wey-gu](https://github.com/wey-gu))_

**macOS**

- The bottom input tray shares the terminal's background, transparency and
  corner coverage. It slides out at its configured opacity while terminal
  space expands continuously, avoiding a transparent flash or an endpoint jump.
  Rounded edges use the same physical-pixel mask as the terminal. The reveal's
  bottom gap stays covered during motion over bright backdrops.
  _(PR [#517](https://github.com/nowledge-co/con-terminal/pull/517) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.154` - 2026-10-23

### Changed

**Settings**

- Settings has a clearer navigation divider, aligned headings and controls,
  and more consistent spacing. Forms adapt to narrow windows and larger
  interface text without crowding labels or fields.
  _(PR [#516](https://github.com/nowledge-co/con-terminal/pull/516) by [@wey-gu](https://github.com/wey-gu))_
- App icons and agent avatars use matching preview tiles with aligned names
  and a separate selection checkmark. Cached thumbnails keep previews crisp
  at different display scales.
  _(PR [#516](https://github.com/nowledge-co/con-terminal/pull/516) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.153` - 2026-10-23

Includes the changes from the cancelled beta.151 and beta.152 release attempts.

### Added

**Files**

- Middle-click a file tab to close it, including inactive tabs. Unsaved changes
  receive the same protection as when using the close button.
  _(PR [#512](https://github.com/nowledge-co/con-terminal/pull/512) by [@frostming](https://github.com/frostming))_

### Fixed

**Settings**

- Closing Settings now leaves window destruction to the native close handler,
  avoiding premature teardown during the close decision. Unsaved-change
  confirmation and keyboard dismissal keep their existing behavior.
  _(PR [#515](https://github.com/nowledge-co/con-terminal/pull/515) by [@wey-gu](https://github.com/wey-gu))_
- Font selectors use the available width and show the complete selected font
  name below the control, wrapping when needed.
  _(PR [#515](https://github.com/nowledge-co/con-terminal/pull/515) by [@wey-gu](https://github.com/wey-gu))_

**Panes**

- Rename Current Surface now shows an inline name field even in an unnamed
  terminal pane. Typing stays in the name field after the command palette closes;
  Enter and Escape return focus to the terminal.
  _(PR [#509](https://github.com/nowledge-co/con-terminal/pull/509) by [@Nitjsefnie](https://github.com/Nitjsefnie); integration [#511](https://github.com/nowledge-co/con-terminal/pull/511) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.152` - 2026-10-23

### Added

**Files**

- Middle-click a file tab to close it, including inactive tabs. Unsaved changes
  receive the same protection as when using the close button.
  _(PR [#512](https://github.com/nowledge-co/con-terminal/pull/512) by [@frostming](https://github.com/frostming))_

## `v0.1.0-beta.151` - 2026-10-23

### Fixed

**Panes**

- Rename Current Surface now shows an inline name field even in a default,
  unnamed terminal pane. It uses the compact pane header and returns to the
  usual layout when editing ends. Typing stays in the name field after the
  command palette closes; Enter and Escape return focus to the terminal.
  _(PR [#509](https://github.com/nowledge-co/con-terminal/pull/509) by [@Nitjsefnie](https://github.com/Nitjsefnie); integration [#511](https://github.com/nowledge-co/con-terminal/pull/511) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.150` - 2026-10-23

### Added

**Tabs**

- Tabs with multiple panes show a compact group of application icons, without
  repeating the same app. This works in horizontal tabs and both vertical tab
  layouts, including tabs containing file panes.
  _(PR [#510](https://github.com/nowledge-co/con-terminal/pull/510) by [@wey-gu](https://github.com/wey-gu))_

### Changed

**Tabs**

- The All Tabs menu uses the same application icons as the tab strip, with
  clearer typography, consistent spacing and a selected-tab checkmark.
  _(PR [#510](https://github.com/nowledge-co/con-terminal/pull/510) by [@wey-gu](https://github.com/wey-gu))_

**Panes**

- File tabs and terminal headers now share a compact height. Surface tabs sit
  beside pane controls in one row instead of stacking beneath a second title,
  with matching typography and quieter close buttons.
  _(PR [#510](https://github.com/nowledge-co/con-terminal/pull/510) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Files**

- Closing a zoomed file pane restores the remaining terminal panes and their
  layout instead of leaving an empty area. Double-clicking a file in the tree
  now keeps it open, just like double-clicking its editor tab.
  _(PR [#510](https://github.com/nowledge-co/con-terminal/pull/510) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.149` - 2026-10-23

### Fixed

**Updates**

- Update notifications and Homebrew updates now wait until the complete release
  is public and its downloads are available, preventing download errors caused
  by links to an unpublished release. Publication retries preserve newer updates
  and recover without rebuilding the app.
  _(PR [#508](https://github.com/nowledge-co/con-terminal/pull/508) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.148` - 2026-10-22

### Changed

**Files**

- Browsing files reuses one temporary editor tab instead of opening a tab for
  every selection. Its title is italic; double-click the tab, edit the file or
  save it to keep it open. Files opened explicitly stay in their own tabs.
  _(PR [#505](https://github.com/nowledge-co/con-terminal/pull/505) by [@frostming](https://github.com/frostming))_

- File tabs have clearer selection, file-type icons and compact controls.
  File names and status information use the UI font, while code stays
  monospace. The status row separates the file path from cursor or image details.
  _(PR [#506](https://github.com/nowledge-co/con-terminal/pull/506) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**macOS**

- File previews and the bottom input bar now share the terminal panes' rounded
  geometry and fine edge treatment, without overlapping corner fills that
  could leave a visible rim in dark themes.
  _(PR [#506](https://github.com/nowledge-co/con-terminal/pull/506) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.147` - 2026-10-22

### Changed

**Files**

- Browsing files reuses one temporary editor tab instead of opening a tab for
  every selection. Its title is italic; double-click the tab, edit the file or
  save it to keep it open. Files opened explicitly stay in their own tabs.
  _(PR [#505](https://github.com/nowledge-co/con-terminal/pull/505) by [@frostming](https://github.com/frostming))_

## `v0.1.0-beta.146` - 2026-10-22

### Fixed

**macOS**

- Windows left mostly off-screen after changing external displays move back
  into view once the display arrangement settles. Fullscreen, minimized and
  Quick Terminal windows keep their existing behavior.
  _(PR [#504](https://github.com/nowledge-co/con-terminal/pull/504) by [@adaiguoguo](https://github.com/adaiguoguo))_

## `v0.1.0-beta.145` - 2026-10-20

### Changed

**macOS**

- Workspace cards follow the window's outer corners, with more even spacing
  around title-bar controls and centred traffic lights.
  _(PR [#496](https://github.com/nowledge-co/con-terminal/pull/496) by [@yetone](https://github.com/yetone))_

### Fixed

**macOS**

- Transparent pane corners stay smooth in light and dark themes, without
  bright speckles or dark rims. The compact title bar no longer has a dark
  strip above the panes. Transparency and blur are preserved.
  _(PR [#502](https://github.com/nowledge-co/con-terminal/pull/502) by [@wey-gu](https://github.com/wey-gu))_

**Linux**

- Terminal output can be scrolled back. The mouse wheel and touchpad move
  through scrollback (or scroll pagers such as `less`), Shift+PgUp and
  Shift+PgDn page through it, and a scrollbar shows the position and can be
  dragged. Shift+wheel scrolls Con's view even inside programs that use the
  mouse.
  _(PR [#499](https://github.com/nowledge-co/con-terminal/pull/499) by [@Towerism](https://github.com/Towerism))_

## `v0.1.0-beta.144` - 2026-10-20

### Fixed

**macOS**

- Split-pane titles and surface tabs use the same native material composition
  as terminal content, avoiding the extra dark outline at their rounded corners.
  _(PR [#501](https://github.com/nowledge-co/con-terminal/pull/501) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.143` - 2026-10-20

### Fixed

**macOS**

- Transparent terminal panes clip content and headers to their rounded corners
  to reduce square color remnants outside the pane outline. A dark rim can
  still be visible around translucent corners; that remains under investigation.
  _(PR [#500](https://github.com/nowledge-co/con-terminal/pull/500) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.142` - 2026-10-19

### Fixed

**macOS**

- Homebrew casks use a supported macOS requirement, fixing installation and
  upgrade failures caused by an obsolete operating-system version check.
  _(PR [#494](https://github.com/nowledge-co/con-terminal/pull/494) by [@colmugx](https://github.com/colmugx))_

## `v0.1.0-beta.141` - 2026-10-18

### Fixed

**macOS**

- Terminal pane corners have smoother, more even contours while preserving
  terminal transparency, blur and the fine pane outline.
  _(PR [#492](https://github.com/nowledge-co/con-terminal/pull/492) by [@wey-gu](https://github.com/wey-gu))_

**Linux**

- Clicks, selection, link hover and mouse input in terminal programs land on
  the character under the pointer at fractional display scales. They no longer
  drift toward the right on wide panes.
  _(PR [#491](https://github.com/nowledge-co/con-terminal/pull/491) by [@Towerism](https://github.com/Towerism))_

## `v0.1.0-beta.140` - 2026-10-17

### Fixed

**macOS**

- Pane gutters match the spacing around the terminal and input areas, without
  reducing the divider's drag target or changing the outer card alignment.
  _(PR [#489](https://github.com/nowledge-co/con-terminal/pull/489) by [@wey-gu](https://github.com/wey-gu))_

**Linux**

- Flatpak packaging uses a standard-size Tail A6 icon so AppStream can find it
  after the artwork update.
  _(PR [#490](https://github.com/nowledge-co/con-terminal/pull/490) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.139` - 2026-10-17

### Changed

**Terminal Identities**

- Tabs and surfaces recognize common editors, language runtimes and developer
  tools through their retained process observations, with colored application
  identities. Unknown programs keep the terminal icon; terminal output does not
  determine application identity. Font-based identities use matched optical
  sizing and centering alongside the existing bitmap icons.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_

**App Icon**

- Tail A6 uses the updated artwork with its subtle built-in shadow across the
  app icon picker and platform packaging.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_

**macOS**

- The terminal sits in a subtly rounded canvas, with an elevated input tray
  aligned to the pane edges. Expanded vertical tabs bring window controls into
  the sidebar, leaving more height for terminal content. Compact navigation
  takes less vertical space, and the input tray fades in place rather than
  sliding the terminal on every animation frame.
  A single tab without sidebars keeps the clean, edge-to-edge terminal layout.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_
- Single and split terminals share quiet rounded edges with both input areas,
  with consistent spacing between panes, the command bar and the window edge.
  The agent panel stays unframed, with its composer aligned to the terminal's
  lower edge and equal visible clearance on its left, right and bottom.
  Surface tabs use clearer labels,
  and compact-tab details use a stable popover with grouped pane context.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_
- Pane resize handles use a short, centered grip on hover and while dragging,
  leaving the full gutter available for resizing.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_
- The floating input bar fades its background and controls together, without
  first opening a separate empty strip. Pane clipping also recovers when native
  backing layers change without a layout-size change.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_
- Dragging a pane keeps vertical tabs in the sidebar instead of briefly opening
  a horizontal strip. Pane drag labels, tab details and the floating command
  bar use a more compact, consistent layout.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_
- Pane headers share application identities with tab navigation. Pane cards and
  input surfaces share the same fine edge treatment. Files and
  Search also give terminal content the top row when the left column has room
  for the window controls.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Linux**

- Full-screen terminal programs such as Claude Code fit within the pane,
  including at fractional display scales. Their right edge and last row no
  longer extend beyond the visible terminal area.
  _(PR [#487](https://github.com/nowledge-co/con-terminal/pull/487) by [@Towerism](https://github.com/Towerism))_

**macOS**

- Closing the other panes no longer leaves the surviving terminal clipped to
  its former split area. Pane drop previews follow rounded pane edges and
  account for the space occupied by dividers.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_
- Rounded terminal clipping also initializes view-backed scroll hosts, rather
  than silently skipping masks when only the terminal child has a backing layer.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_
- Full-screen terminal applications can extend their edge colors into unused
  grid padding on macOS. Explicit native padding-color settings stay unchanged.
  _(PR [#488](https://github.com/nowledge-co/con-terminal/pull/488) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.138` - 2026-10-16

### Changed

**Vertical Tabs**

- Expanded tabs use the full sidebar width and a compact toolbar, with refined
  selection fills, hover-only close controls and icons shared with horizontal
  tabs. Icons move smoothly between compact and expanded navigation; working
  tabs use a rotating ring or pulsing bars to suit the available space.
  _(PR [#483](https://github.com/nowledge-co/con-terminal/pull/483) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Tabs**

- Agent tab icons no longer change when output mentions another product.
  _(PR [#482](https://github.com/nowledge-co/con-terminal/pull/482) by [@adaiguoguo](https://github.com/adaiguoguo))_
- Reopening a window with vertical tabs no longer leaves an empty horizontal
  capsule in the titlebar.
  _(PR [#483](https://github.com/nowledge-co/con-terminal/pull/483) by [@wey-gu](https://github.com/wey-gu))_

**Release Reliability**

- macOS and Linux release builds switch download sources when Zig setup stalls,
  rather than waiting indefinitely. Downloaded toolchains are checked against
  pinned official checksums before use. This release includes the tab changes
  from beta.136 and beta.137, whose publication was cancelled.
  _(PR [#484](https://github.com/nowledge-co/con-terminal/pull/484) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.137` - 2026-10-16

### Changed

**Vertical Tabs**

- Expanded tabs use the full sidebar width, with Files, Search and New Tab in
  a compact toolbar above the list. Refined selection fills, icon sizing and
  hover-only close controls keep navigation compact in light and dark themes.
  _(PR [#483](https://github.com/nowledge-co/con-terminal/pull/483) by [@wey-gu](https://github.com/wey-gu))_
- Icons move smoothly between the compact rail and expanded list. Compact
  working tabs keep their icon inside a rotating ring; expanded tabs use the
  same pulsing bars as horizontal tabs. Motion respects Reduce Motion.
  _(PR [#483](https://github.com/nowledge-co/con-terminal/pull/483) by [@wey-gu](https://github.com/wey-gu))_
- Built-in tab icons now match across horizontal and vertical navigation.
  Application logos and custom tab colors are preserved.
  _(PR [#483](https://github.com/nowledge-co/con-terminal/pull/483) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Tabs**

- Reopening a window with multiple vertical tabs no longer leaves an empty
  horizontal capsule in the titlebar.
  _(PR [#483](https://github.com/nowledge-co/con-terminal/pull/483) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.136` - 2026-10-16

### Fixed

**Tabs**

- Agent tab icons no longer switch to another product when chat, code or tool
  output mentions it. When the agent cannot be identified, such as behind a
  shell wrapper like Kiro CLI's terminal integration, tmux or ssh, the tab
  shows the terminal icon instead of a guessed brand.
  _(PR [#482](https://github.com/nowledge-co/con-terminal/pull/482) by [@adaiguoguo](https://github.com/adaiguoguo))_

## `v0.1.0-beta.135` - 2026-10-14

### Changed

**Agent UI**

- Read each reply in order: reasoning and tool activity, then the answer. Live
  tools and approvals scroll with the conversation, and the input no longer
  covers messages or tables.
  _(PR [#481](https://github.com/nowledge-co/con-terminal/pull/481) by [@wey-gu](https://github.com/wey-gu))_
- Reasoning and tool calls use compact, aligned disclosures with one output
  surface. Refined model controls, message spacing, code blocks and panel edges
  make the chat easier to scan.
  _(PR [#481](https://github.com/nowledge-co/con-terminal/pull/481) by [@wey-gu](https://github.com/wey-gu))_
- Working feedback appears immediately after sending a message, before the first
  response token. It uses the same gentle pulsing bars as horizontal tabs and
  respects reduced motion.
  _(PR [#481](https://github.com/nowledge-co/con-terminal/pull/481) by [@wey-gu](https://github.com/wey-gu))_
- Long replies keep a Continue reading control with expansion feedback and a
  Show less action, instead of a disappearing block-count button.
  _(PR [#481](https://github.com/nowledge-co/con-terminal/pull/481) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.134` - 2026-10-14

### Changed

**Agent UI**

- Busy tabs use three gently pulsing bars. Chat metadata, thought disclosures,
  and tool cards have clearer text and quieter, more consistent surfaces.
  _(PR [#479](https://github.com/nowledge-co/con-terminal/pull/479) by [@wey-gu](https://github.com/wey-gu))_
- The agent panel has a quieter header edge and a subtle material difference
  from the titlebar, including with light, transparent chrome.
  _(PR [#479](https://github.com/nowledge-co/con-terminal/pull/479) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Responsiveness**

- Continuous agent output yields between bounded batches so its event queue
  cannot indefinitely occupy the foreground dispatcher.
  _(PR [#479](https://github.com/nowledge-co/con-terminal/pull/479) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.133` - 2026-10-14

### Fixed

**macOS releases**

- Correct the architecture check that blocked both macOS packages after a
  successful build. App and companion CLI binaries now share the same tested
  check before upload and packaging.
  _(PR [#477](https://github.com/nowledge-co/con-terminal/pull/477) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.132` - 2026-10-14

### Fixed

**macOS releases**

- Intel and Apple Silicon builds now share separate Apple Silicon packaging
  jobs, so signing and notarization can be retried without rebuilding the app.
  Intel compilation remains native, and both packages must pass all existing
  signature, ticket and installer checks before publication.
  _(PR [#475](https://github.com/nowledge-co/con-terminal/pull/475) by [@wey-gu](https://github.com/wey-gu))_
- macOS release builds reuse the runner's installed CMake instead of upgrading
  and compiling it from source during setup.
  _(PR [#475](https://github.com/nowledge-co/con-terminal/pull/475) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.131` - 2026-10-13

### Changed

**Panes**

- Split-pane titles stay centered in narrow and wide panes. Zoom and close
  controls appear on hover without moving the title, with clearer labels and
  consistent button spacing in light and dark themes.
  _(PR [#473](https://github.com/nowledge-co/con-terminal/pull/473) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**macOS releases**

- Packaging retries interrupted Apple ticket downloads before giving up.
  Both the app and disk image must still pass signature and notarization-ticket
  checks before publication.
  _(PR [#473](https://github.com/nowledge-co/con-terminal/pull/473) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.130` - 2026-10-13

### Changed

**Tabs and input**

- Horizontal tabs keep equal widths with a compact maximum, leaving more room
  to drag the window. Generic tab identities use small, cached color icons.
  Tabs shrink before scrolling, and an All tabs menu keeps hidden tabs directly
  accessible by name. Paging arrows sit outside the labels when tabs overflow;
  wheel scrolling works over the tab buttons themselves.
  _(PR [#472](https://github.com/nowledge-co/con-terminal/pull/472) by [@wey-gu](https://github.com/wey-gu))_
- Opening and closing horizontal tabs smoothly redistributes their space.
  Closing a tab still closes its terminal immediately. Dragging and Reduce
  Motion use the final layout without a transition.
  _(PR [#472](https://github.com/nowledge-co/con-terminal/pull/472) by [@wey-gu](https://github.com/wey-gu))_
- Smart, Shell and Agent input modes have distinct framed icons. The bottom
  bar and agent composer share a consistent send button, with clearer empty
  and ready states. The agent composer keeps its action aligned in multiline
  drafts and fits narrow panels.
  _(PR [#472](https://github.com/nowledge-co/con-terminal/pull/472) by [@wey-gu](https://github.com/wey-gu))_
- The pane target picker is more compact, with clearer selected counts,
  keyboard hints, selection checks and a separate focused-pane indicator.
  It sits closer to its control and follows multiline input height. Quieter
  mode artwork and balanced insets keep the bottom bar unobtrusive.
  Presets and pane tiles share aligned edges and spacing, with quieter neutral
  selection fills in light and dark themes.
  _(PR [#472](https://github.com/nowledge-co/con-terminal/pull/472) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.129` - 2026-10-13

### Added

**Built-in agent**

- Choose **Codex Local** to use an installed Codex CLI's login, configured
  endpoint, and model with Con's built-in agent. Leave the model blank to follow
  Codex's default, or fetch its available models in Settings. Replies stream in
  the agent panel, while commands and edits still use Con's tools and approvals.
  Requires a recent Codex CLI; this does not provide offline inference. _(PR
  [#471](https://github.com/nowledge-co/con-terminal/pull/471) by
  [@sundy-li](https://github.com/sundy-li))_

### Changed

**Documentation**

- The README now shows the current Tail A6 app icon. _(PR
  [#470](https://github.com/nowledge-co/con-terminal/pull/470) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.128` - 2026-10-12

### Fixed

**Window tabs**

- Horizontal tabs share the available width equally, so AI name updates no
  longer move neighbouring tabs. Long names truncate with full-name tooltips;
  narrow windows allow horizontal scrolling instead of shrinking targets away.
  A quiet outer capsule groups the strip, with fixed icon and title positions
  and an independent hover-only close control on the right. Selecting a tab
  brings it into view without pulling the strip back during ordinary scrolling.
  _(PR [#469](https://github.com/nowledge-co/con-terminal/pull/469) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.127` - 2026-10-12

### Changed

**Window tabs**

- Horizontal tabs share a compact tray with even insets, a distinct selected
  tab, and readable labels in light and dark themes, without increasing titlebar
  height. Close controls appear beside the name on hover without shifting the
  text; long names use the available space and remain visible in tooltips. _(PR
  [#468](https://github.com/nowledge-co/con-terminal/pull/468) by
  [@wey-gu](https://github.com/wey-gu))_

**Window controls**

- Titlebar panel buttons use quiet neutral fills to show which panels are open,
  with more consistent icons and hover feedback. Icons remain centred when
  the UI font size is increased. _(PR
  [#468](https://github.com/nowledge-co/con-terminal/pull/468) by
  [@wey-gu](https://github.com/wey-gu))_

**Input bar**

- The bottom input bar has quieter mode controls, clearer pane-target labels,
  and a compact circular send button that stands out when input is ready.
  Its height, mode-switch shortcuts, and input behavior stay unchanged. _(PR
  [#468](https://github.com/nowledge-co/con-terminal/pull/468) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Window tabs**

- Dragged tabs use a matching capsule preview. Reordering remains stable near
  the right end of the strip, including tabs with different widths. _(PR
  [#468](https://github.com/nowledge-co/con-terminal/pull/468) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.126` - 2026-10-11

### Changed

**Panel motion**

- Left and right sidebars slide with continuous, non-bouncing motion, including
  when reversed mid-transition. Agent-panel text keeps its layout while the
  panel moves. Compact and expanded vertical tabs share the same motion in
  both directions. The bottom input bar uses the same smooth motion without
  fading or compressing its contents. System Reduce Motion preferences remain
  respected. _(PR [#466](https://github.com/nowledge-co/con-terminal/pull/466) by [@wey-gu](https://github.com/wey-gu))_
- Input modes share one text inset so switching modes does not shift the cursor.
  Input controls have consistent shapes and clearer send states; the compact
  tab rail separates tools from sessions with spacing rather than extra lines.
  _(PR [#466](https://github.com/nowledge-co/con-terminal/pull/466) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.125` - 2026-10-11

### Changed

**Agent panel**

- Agent activity appears in one compact summary, without repeated loading
  indicators or competing divider lines. Tool details wrap below the action
  label, and session controls fit narrow panels. _(PR
  [#464](https://github.com/nowledge-co/con-terminal/pull/464) by
  [@wey-gu](https://github.com/wey-gu))_

**Window chrome**

- Sidebars and the bottom input bar share the titlebar's translucent material,
  with quieter, consistent edges around the terminal. Window Chrome adjusts
  these areas together; Terminal Glass stays independent. _(PR
  [#464](https://github.com/nowledge-co/con-terminal/pull/464) by
  [@wey-gu](https://github.com/wey-gu))_

**App icons**

- Tail A6 is now the default app icon across macOS, Windows, and Linux,
  including Flatpak packages. Previously saved icon choices stay unchanged;
  Classic remains available in Settings → Appearance. _(PR
  [#462](https://github.com/nowledge-co/con-terminal/pull/462) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Agent panel**

- Approval buttons stay visible when the tool area sizes itself to its
  contents, while longer tool output remains scrollable. _(PR
  [#464](https://github.com/nowledge-co/con-terminal/pull/464) by
  [@wey-gu](https://github.com/wey-gu))_

### Added

**Windows, Linux**

- Preview app icons in running Windows and Linux X11 windows. On Linux,
  saving also updates the user launcher icon outside Flatpak; desktops may
  cache the old image. Windows pinned shortcuts keep the installed icon,
  and Wayland does not yet support live window previews. _(PR
  [#462](https://github.com/nowledge-co/con-terminal/pull/462),
  [#463](https://github.com/nowledge-co/con-terminal/pull/463) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.124` - 2026-10-10

### Changed

**Vertical tabs**

- Compact tabs have smaller, balanced selection fills without smaller click
  or drag targets. Shell tabs use clearer terminal-window icons, and Search
  uses a simpler magnifying glass. Expanded tabs have lighter selection fills
  and tighter spacing; their titles and directory labels scale with UI font size.
  _(PR [#460](https://github.com/nowledge-co/con-terminal/pull/460) by
  [@wey-gu](https://github.com/wey-gu))_
- Tab context menus use the system UI font instead of inheriting the terminal's
  monospace font. _(PR
  [#460](https://github.com/nowledge-co/con-terminal/pull/460) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Terminal pane edges**

- Keep Windows resize fills aligned with the current pane size rather than
  the previous frame, without stretching terminal text. macOS native terminal
  edges now use the same physical-pixel alignment as pane dividers. Neither
  change overrides Terminal Glass or widens the dividers. _(PR
  [#460](https://github.com/nowledge-co/con-terminal/pull/460) by
  [@wey-gu](https://github.com/wey-gu))_

**macOS**

- Keep transparent terminal panes and surrounding panels in sync during resize
  and show/hide transitions, preventing brief flashes of the background without
  turning off transparency or blur. Ordinary terminal updates retain their
  asynchronous rendering path. _(PR
  [#460](https://github.com/nowledge-co/con-terminal/pull/460) by
  [@wey-gu](https://github.com/wey-gu))_
- Avoid overlapping terminal backgrounds when creating tabs or split panes,
  or switching tabs with Terminal Glass enabled. Rapid tab switching no longer
  leaves a delayed hide for a tab that has already become active again. _(PR
  [#460](https://github.com/nowledge-co/con-terminal/pull/460) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.123` - 2026-10-10

### Changed

**Program-status guide**

- Clarify how to forward program status through SSH and tmux, including
  capability detection and passthrough examples. _(PR
  [#455](https://github.com/nowledge-co/con-terminal/pull/455) by
  [@wey-gu](https://github.com/wey-gu))_

**Developer Experience**

- Add regression tests for program-status lifecycles, input acknowledgement,
  bounded report storage and sidebar layout at different UI font sizes in
  light and dark themes. _(PRs
  [#456](https://github.com/nowledge-co/con-terminal/pull/456) and
  [#457](https://github.com/nowledge-co/con-terminal/pull/457) by
  [@wey-gu](https://github.com/wey-gu))_
- Add reproducible lifecycle and load fixtures, a retained reducer benchmark,
  and native Windows/Linux CI coverage for sidebar layout. These checks do
  not replace physical-window frame-rate or input-latency testing. _(PR
  [#458](https://github.com/nowledge-co/con-terminal/pull/458) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.122` - 2026-10-09

### Added

**Terminal program status**

- Programs that support OSC 7501 can report activity, completion, or a request
  for attention on macOS, Windows and Linux. Hover a tab to read its status message.
  Running work uses a compact progress ring; waiting, errors and completion
  use a single centered icon without stacked badges or extra animation.
  _(PRs [#449](https://github.com/nowledge-co/con-terminal/pull/449),
  [#450](https://github.com/nowledge-co/con-terminal/pull/450) and
  [#451](https://github.com/nowledge-co/con-terminal/pull/451) by
  [@wey-gu](https://github.com/wey-gu))_
- The [program-status guide](docs/program-status.md) covers capability
  detection, shell examples and SSH/tmux forwarding. Applications need to emit
  the protocol; Con does not automatically instrument every CLI. _(PR
  [#452](https://github.com/nowledge-co/con-terminal/pull/452) by
  [@wey-gu](https://github.com/wey-gu))_

**HTML files**

- Open the current HTML file in your default browser from its editor tab bar.
  The action opens the saved file without changing unsaved edits, supports
  `.html` and `.htm`, and reports launch errors in a notification. _(PR
  [#453](https://github.com/nowledge-co/con-terminal/pull/453) by
  [@sunny0826](https://github.com/sunny0826))_

### Fixed

**Agent handoff**

- Retry briefly when a newly installed ACP executable is temporarily busy,
  rather than failing the launch immediately. Retries are bounded and do not
  change tool approval or execution policy. _(PR [#449](https://github.com/nowledge-co/con-terminal/pull/449)
  by [@wey-gu](https://github.com/wey-gu))_

### Changed

**Panes**

- Editor panes show their files in one compact tab bar instead of a title bar
  plus a separate tab row. The open file's name appears once, unsaved files
  get a small dot, and unfocused panes use a quieter tab fill. File tabs scroll
  horizontally when needed, while pane controls stay visible. _(PR
  [#448](https://github.com/nowledge-co/con-terminal/pull/448) by
  [@sunny0826](https://github.com/sunny0826))_

## `v0.1.0-beta.121` - 2026-10-08

### Changed

**Sidebar**

- Expanded vertical tabs appear only in the labeled list, rather than repeating
  in the adjacent icon rail. Compact tab navigation remains available beside
  Files and Search. _(PR [#442](https://github.com/nowledge-co/con-terminal/pull/442) by [@wey-gu](https://github.com/wey-gu))_
- Compact tab hover cards have balanced padding and clearer title, path and
  status spacing, without an extra strip along the left edge. Sidebar selection
  uses a single background cue instead of an additional green stripe; custom
  tab colors remain available. _(PR [#442](https://github.com/nowledge-co/con-terminal/pull/442) by [@wey-gu](https://github.com/wey-gu))_
- Tab names remain readable when inactive. The list shows concise working
  directory names; compact hover cards show the full path and omit redundant
  single-pane titles. _(PR [#442](https://github.com/nowledge-co/con-terminal/pull/442) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Keyboard focus**

- Blank title-bar and sidebar/panel divider clicks preserve the active input,
  so moving or adjusting the layout does not leave typing directed at window
  chrome instead of the terminal or input field. _(PR [#441](https://github.com/nowledge-co/con-terminal/pull/441) by [@wey-gu](https://github.com/wey-gu))_

**Sidebar**

- Sidebar text, file-tree icons and search results use solid theme colors instead
  of extra transparency, improving readability on translucent windows. The
  underlying macOS edge-rendering issue remains tracked in
  [#439](https://github.com/nowledge-co/con-terminal/issues/439).
  _(PR [#442](https://github.com/nowledge-co/con-terminal/pull/442) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.120` - 2026-10-08

### Fixed

**Appearance**

- Inactive tab titles and icons stay legible on transparent window chrome,
  especially in dark themes, without fading the interiors of their glyphs.
  _(PR [#437](https://github.com/nowledge-co/con-terminal/pull/437) by
  [@wey-gu](https://github.com/wey-gu))_
- Title-bar buttons have balanced vertical spacing and quieter panel-toggle
  states, with consistent hover and press feedback. Shortcut hints and terminal
  focus are preserved. _(PR [#438](https://github.com/nowledge-co/con-terminal/pull/438)
  by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.119` - 2026-10-05

### Fixed

**macOS terminal input**

- Text entered through remote-control apps that send Unicode with a placeholder
  keycode now appears correctly in terminal panes instead of repeating the same
  letter. _(PR [#435](https://github.com/nowledge-co/con-terminal/pull/435)
  by [@zerob13](https://github.com/zerob13))_

## `v0.1.0-beta.118` - 2026-10-03

### Fixed

**Agent and CLI**

- The agent no longer mistakes commands such as `etcd --version` for a change
  of working directory. _(PR [#428](https://github.com/nowledge-co/con-terminal/pull/428)
  by [@Fengzdadi](https://github.com/Fengzdadi))_
- `con-cli agent ask` now ends plain-text replies with a newline, keeping the
  next shell prompt on its own line. _(PR
  [#429](https://github.com/nowledge-co/con-terminal/pull/429) by
  [@Fengzdadi](https://github.com/Fengzdadi))_

**Files**

- The Files panel now updates as files and folders are created, renamed, or
  removed, without losing expanded folders or the selected file. _(PR
  [#431](https://github.com/nowledge-co/con-terminal/pull/431) by
  [@adaiguoguo](https://github.com/adaiguoguo))_

## `v0.1.0-beta.117` - 2026-09-29

### Changed

**Appearance**

- The agent panel now feels like part of the translucent window instead of a
  separate dark block. Its empty-state text is easier to read, and the send
  controls stay quiet until there is something to send. The Ask input now sits
  level with the other two modes. _(PR
  [#426](https://github.com/nowledge-co/con-terminal/pull/426) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.116` - 2026-09-29

### Added

**macOS terminal links**

- Command-click a detected local file link in the terminal to open text in Con's
  editor or an image in its preview. Links with `:line[:column]` jump to that place;
  documents and folders still open in their associated app. _(PR
  [#419](https://github.com/nowledge-co/con-terminal/pull/419) by
  [@adaiguoguo](https://github.com/adaiguoguo))_

### Fixed

**Appearance and editor**

- Theme changes now refresh controls and scrollbars together, while UI font
  changes stay in sync across the interface.
  Editor diagnostics continue to arrive even when the editor is out of view.
  _(PR [#423](https://github.com/nowledge-co/con-terminal/pull/423) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Tabs**

- Tabs sit more naturally on transparent title bars. The close button has a
  larger click target. On macOS, returning to one tab no longer resizes the
  title bar and terminal, avoiding a dark strip during the change. _(PR
  [#422](https://github.com/nowledge-co/con-terminal/pull/422) by
  [@wey-gu](https://github.com/wey-gu))_

**Input bar and search**

- On macOS, showing or hiding the input bar no longer leaves a brief dark
  placeholder across the bottom of the terminal. The sidebar's file search
  uses a single-line field with clearer type and compact match options. _(PR
  [#422](https://github.com/nowledge-co/con-terminal/pull/422) by
  [@wey-gu](https://github.com/wey-gu))_

**Command Palette**

- Search results remain fully visible and scrollable instead of collapsing below
  the search field, including in shorter windows. _(PR
  [#421](https://github.com/nowledge-co/con-terminal/pull/421) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.115` - 2026-09-28

### Changed

**Appearance**

- The tab bar, sidebar, and input bar now share the terminal's background color
  and transparency instead of appearing as separate tinted blocks. Selected
  tabs and the input divider remain easy to distinguish. On macOS, window blur
  follows the effective Ghostty setting without stacking a second blur layer.
  _(PR [#417](https://github.com/nowledge-co/con-terminal/pull/417) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

### Fixed

**Settings**

- If Con cannot load its settings, it now shows the file and error with a way
  to fix the file or update Con, then retry. It no longer silently ignores a
  new-window request or exits without an in-app explanation. Your settings are
  not reset. _(PR
  [#416](https://github.com/nowledge-co/con-terminal/pull/416) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.114` - 2026-09-28

### Fixed

**Tabs**

- Busy indicators keep moving while Con is visible but inactive, and resume
  when its window is uncovered. _(PR
  [#413](https://github.com/nowledge-co/con-terminal/pull/413) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Window layout**

- New windows keep your sidebar, input bar, and agent panel visibility choices
  without bringing back the previous window's terminal tabs. _(PR
  [#414](https://github.com/nowledge-co/con-terminal/pull/414) by
  [@adaiguoguo](https://github.com/adaiguoguo))_

## `v0.1.0-beta.113` - 2026-09-27

### Fixed

**Terminal · macOS**

- Cmd+C now copies text selected inside mouse-aware terminal apps such as
  Codex, while preserving normal terminal selection and link copying. _(PR
  [#412](https://github.com/nowledge-co/con-terminal/pull/412) by
  [@adaiguoguo](https://github.com/adaiguoguo))_

**Input**

- Enter submits from the bottom input bar and compact agent composer without
  inserting or removing text; Shift-Enter still adds a new line. _(PR
  [#410](https://github.com/nowledge-co/con-terminal/pull/410) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Command palette**

- Pressing Enter twice during the closing animation no longer runs the same
  command twice. _(PR
  [#410](https://github.com/nowledge-co/con-terminal/pull/410) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

## `v0.1.0-beta.112` - 2026-09-27

### Added

**Agent**

- On macOS, hand a Codex, Cursor, or Kimi session to another supported agent
  without losing the working directory and relevant conversation context.
  Con shows when the instruction was sent and keeps a recovery path if delivery
  cannot be confirmed. _(PR
  [#401](https://github.com/nowledge-co/con-terminal/pull/401) by
  [@sunny0826](https://github.com/sunny0826))_

### Changed

**Tabs**

- Tabs and the sidebar now show activity and progress without moving app icons.
  They also make errors, input requests, and paused sessions easier to spot.
  _(PR [#405](https://github.com/nowledge-co/con-terminal/pull/405) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

### Fixed

**Agent**

- Shift-Enter inserts a new line when editing an earlier message instead of
  sending it. _(PR [#402](https://github.com/nowledge-co/con-terminal/pull/402)
  by [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Input bar**

- The input bar keeps its size when you resize the window or change input
  modes. _(PR [#405](https://github.com/nowledge-co/con-terminal/pull/405) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Images · Linux**

- Magnified Kitty images keep their visible edges instead of disappearing at
  the viewport boundary. _(PR
  [#402](https://github.com/nowledge-co/con-terminal/pull/402) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Terminal · macOS**

- Command-click can open terminal links inside mouse-aware apps such as Codex
  CLI without changing their normal click behavior. For long, wrapped sign-in
  links, hover and press Command-C to copy the complete address without
  selecting every line. _(PR
  [#404](https://github.com/nowledge-co/con-terminal/pull/404) and
  [#406](https://github.com/nowledge-co/con-terminal/pull/406) by
  [@wey-gu](https://github.com/wey-gu))_

---

## `v0.1.0-beta.111` - 2026-09-24

### Changed

**Files**

- The sidebar now gives more file types and familiar project files their own
  icons, including YAML, TOML, archives, fonts, lockfiles, and Dockerfiles.
  _(PR [#400](https://github.com/nowledge-co/con-terminal/pull/400) by
  [@frostming](https://github.com/frostming))_

### Fixed

**Agent**

- Repeated terminal waits now report when the visible screen has not changed,
  instead of inviting the agent to keep polling without a next step. _(PR
  [#399](https://github.com/nowledge-co/con-terminal/pull/399) by
  [@adaiguoguo](https://github.com/adaiguoguo))_

**Updates and Releases**

- macOS release builds now prepare Ghostty's dependencies before compilation,
  avoiding a recurring download failure that could delay Intel and Apple
  Silicon packages. _(PR
  [#398](https://github.com/nowledge-co/con-terminal/pull/398) by
  [@wey-gu](https://github.com/wey-gu))_

---

## `v0.1.0-beta.110` - 2026-09-24

### Fixed

**Tabs**

- Tabs running Claude Code and other recognized agent CLIs no longer ask the
  suggestion model to rename them on every status tick. A changed task title
  can still update the tab label. _(PR
  [#391](https://github.com/nowledge-co/con-terminal/pull/391) by
  [@adaiguoguo](https://github.com/adaiguoguo))_

**Agent**

- Shell probes now return the terminal's host, path, and environment facts
  reliably. On zsh, repeated probes no longer leave the prompt stuck in a
  continuation state. _(PR
  [#392](https://github.com/nowledge-co/con-terminal/pull/392) by
  [@adaiguoguo](https://github.com/adaiguoguo))_

**Files**

- File-type icons in the sidebar now use the bundled icon font correctly,
  instead of showing missing-glyph boxes on macOS. _(PR
  [#393](https://github.com/nowledge-co/con-terminal/pull/393) by
  [@adaiguoguo](https://github.com/adaiguoguo))_

---

## `v0.1.0-beta.109` - 2026-09-23

### Fixed

**Settings**

- Ghostty configuration errors now include actionable diagnostic details while
  keeping long error lists contained and scrollable. Generated configuration
  locations are labeled clearly, and real include paths retain their line
  numbers. _(PR [#384](https://github.com/nowledge-co/con-terminal/pull/384)
  by [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_
- Settings text now scales consistently with UI Size and remains readable in
  muted states and narrow windows. Wrapped rows no longer clip, key controls
  stay accessible, and icon previews render more cleanly. _(PR
  [#389](https://github.com/nowledge-co/con-terminal/pull/389) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Linux**

- Terminal mouse input now follows applications' requested protocol across
  clicks, drags, hover motion, and wheel events. Selection, terminal padding,
  button chords, and releases outside the grid are handled without losing
  gesture state. _(PR
  [#387](https://github.com/nowledge-co/con-terminal/pull/387) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.108` - 2026-09-23

### Fixed

**Windows, Linux**

- Terminal apps that use synchronized output now update as complete frames
  instead of briefly exposing partially drawn content. Con also recovers safely
  when an application leaves a synchronized update open. _(PR
  [#380](https://github.com/nowledge-co/con-terminal/pull/380) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_
- Combining marks, variation selectors, emoji sequences, and other multi-codepoint
  characters now remain intact across rendering, selection, search, links, and
  transcript extraction. Wide characters also keep their correct terminal-cell
  boundaries. _(PR
  [#382](https://github.com/nowledge-co/con-terminal/pull/382) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.107` - 2026-09-22

### Changed

**AI**

- ChatGPT Subscription now refreshes the current model catalog with valid OAuth
  credentials, remembers the last successful catalog per account, and offers
  each model's supported reasoning-effort choices. New configurations default
  to GPT-5.6 Sol, while saved retired selections remain visible with a clear
  replacement hint. _(PR
  [#377](https://github.com/nowledge-co/con-terminal/pull/377) by
  [@sunny0826](https://github.com/sunny0826))_

### Fixed

**macOS**

- The Settings window's native traffic-light buttons now align vertically with
  the title and save controls. _(PR
  [#376](https://github.com/nowledge-co/con-terminal/pull/376) by
  [@sunny0826](https://github.com/sunny0826))_

---

## `v0.1.0-beta.106` - 2026-09-22

### Fixed

**Windows, Linux**

- Text concealed by terminal applications now stays hidden while remaining
  available to copy and search. Backgrounds, selections, and cursors continue
  to render normally. _(PR
  [#378](https://github.com/nowledge-co/con-terminal/pull/378) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.105` - 2026-09-21

### Changed

**Configuration**

- Con now uses a single Ghostty-style configuration file: `con.conf` on macOS
  and Linux, and `con-terminal.conf` on Windows. Native terminal options use
  their Ghostty names, while Con-specific settings remain clearly namespaced.
  Existing `config.ghostty` and legacy TOML configurations migrate without
  modifying the originals. _(PR
  [#373](https://github.com/nowledge-co/con-terminal/pull/373) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_
- macOS can import an existing Ghostty setup during first launch or later from
  Settings. Imports are validated before replacing anything, preserve Con's
  own settings, copy referenced resources into a self-contained snapshot, and
  keep a backup of the previous configuration. The same import and export
  workflow is available through `con-cli`. _(PR
  [#373](https://github.com/nowledge-co/con-terminal/pull/373) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_
- Workspace layout profiles now use the same readable line-oriented style in
  `.con/workspace.ghostty`. Existing `.con/workspace.toml` profiles remain
  readable and are never overwritten. _(PR
  [#373](https://github.com/nowledge-co/con-terminal/pull/373) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.104` - 2026-09-21

### Added

**AI**

- Con's replies now use a purpose-made raccoon avatar. Two optional
  raccoon-girl variants are available under **Settings > Appearance > Agent
  Avatar**, with immediate preview and persistent selection. _(PR
  [#372](https://github.com/nowledge-co/con-terminal/pull/372) by
  [@wey-gu](https://github.com/wey-gu))_

### Changed

**Settings**

- Settings now remains usable in narrow windows, with responsive controls,
  readable wrapping, and a compact provider picker down to phone-sized widths.
  Desktop layouts keep their existing density. _(PR
  [#368](https://github.com/nowledge-co/con-terminal/pull/368) by
  [@zerob13](https://github.com/zerob13))_

**Developer Experience**

- The repository development guide now follows the standard `AGENTS.md`
  convention, so supported coding agents can discover the same project
  instructions without a tool-specific entry point. _(PR
  [#369](https://github.com/nowledge-co/con-terminal/pull/369) by
  [@zerob13](https://github.com/zerob13))_

### Fixed

**macOS**

- Terminal apps can now change the system pointer shape, including link,
  text, crosshair, and resize cursors. Pointer hiding requested while typing is
  also restored safely across panes, windows, and focus changes. _(PR
  [#370](https://github.com/nowledge-co/con-terminal/pull/370) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.103` - 2026-09-20

### Added

**Windows, Linux**

- Links embedded by terminal apps now show their real destination while Ctrl is
  held and open with Ctrl-click. Unsafe destinations are blocked using the same
  policy as macOS, while ordinary visible URLs continue to work as before.
  _(PR [#366](https://github.com/nowledge-co/con-terminal/pull/366) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_
- **Find in Terminal** is now available with Ctrl+F, including scrollback
  search, match counts, next and previous navigation, and in-terminal
  highlights. The command palette and configurable shortcut use the same
  search. _(PR [#367](https://github.com/nowledge-co/con-terminal/pull/367) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.102` - 2026-09-20

### Fixed

**Windows, Linux**

- Cursor shape and blinking now follow requests from shells, editors, and other
  terminal apps, including steady, blinking, bar, block, and underline cursors.
  _(PR [#364](https://github.com/nowledge-co/con-terminal/pull/364) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Windows**

- Terminal contents now stay aligned with ConPTY when panes grow or reflow,
  avoiding stale scrollback being pulled into the visible screen during a
  resize. _(PR [#365](https://github.com/nowledge-co/con-terminal/pull/365) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.101` - 2026-09-20

### Fixed

**macOS**

- Terminal programs can no longer read the system clipboard without approval.
  Copy and paste initiated by the user continue to work normally. _(PR
  [#361](https://github.com/nowledge-co/con-terminal/pull/361) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Windows, Linux**

- Terminal apps that request focus reporting now receive accurate updates when
  focus moves between panes, windows, dialogs, and Con's input surfaces. This
  improves focus-aware behavior in editors and other TUIs. _(PR
  [#362](https://github.com/nowledge-co/con-terminal/pull/362) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.100` - 2026-09-19

### Added

**Tabs**

- Tabs now show the mark of a recognized coding agent running in the terminal,
  making parallel agent sessions easier to scan without changing tab names or
  SSH context. _(PR
  [#360](https://github.com/nowledge-co/con-terminal/pull/360) by
  [@sunny0826](https://github.com/sunny0826))_

### Fixed

**macOS**

- Saved alternate app icons now appear consistently in Finder and system
  search, while unsaved previews remain limited to the Dock and Cmd-Tab.
  Choosing Classic restores the bundled icon. _(PR
  [#359](https://github.com/nowledge-co/con-terminal/pull/359) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.99` - 2026-09-18

### Added

**Files**

- The file tree now shows distinct, theme-aware icons for common languages,
  configuration files, images, folders, and unknown files. The editor also
  gains syntax highlighting for Java, Kotlin, Ruby, C, C++, and Zig files.
  _(PR [#357](https://github.com/nowledge-co/con-terminal/pull/357) by
  [@Aumnertic](https://github.com/Aumnertic))_

**Tabs**

- Tab icons now reflect activity and attention states reported through terminal
  titles, including work happening on hidden surfaces. Custom tab names remain
  unchanged. _(PR [#358](https://github.com/nowledge-co/con-terminal/pull/358)
  by [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.98` - 2026-09-16

### Fixed

**Terminal**

- TUI applications can now copy plain text to the system clipboard by default,
  matching established terminal behavior. Explicit opt-outs, clipboard read
  protection, text validation, and payload limits remain in place. _(PR
  [#356](https://github.com/nowledge-co/con-terminal/pull/356) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Windows**

- Terminal text now uses foreground-aware DirectWrite grayscale correction,
  improving edge weight on both light and dark backgrounds without restoring
  ClearType color fringes. CJK text retains its tuned contrast profile. _(PR
  [#349](https://github.com/nowledge-co/con-terminal/pull/349) by
  [@batkiz](https://github.com/batkiz))_

---

## `v0.1.0-beta.97` - 2026-09-09

### Added

**Terminal**

- New panes can now start with a shell command chosen in Settings, while an
  empty setting continues to follow the platform default. Commands with
  arguments and quoted paths are supported. _(PR
  [#350](https://github.com/nowledge-co/con-terminal/pull/350) by
  [@batkiz](https://github.com/batkiz))_

- Terminal fonts can now use an ordered fallback list, so CJK text, symbols,
  emoji, and prompt icons resolve predictably without replacing the primary
  monospace font. The setting is available under Appearance > Fonts and is
  applied consistently on macOS, Windows, and Linux. _(PR
  [#348](https://github.com/nowledge-co/con-terminal/pull/348) by
  [@batkiz](https://github.com/batkiz))_

### Changed

**Appearance**

- Icons in terminal chrome and app UI now follow the configured terminal and
  UI font sizes, with bounded scaling that keeps compact controls balanced.
  _(PR [#354](https://github.com/nowledge-co/con-terminal/pull/354) by
  [@batkiz](https://github.com/batkiz))_

---

## `v0.1.0-beta.96` - 2026-09-07

### Changed

**Terminal runtime**

- Updated libghostty to its September 4 revision, improving extended-key
  compatibility, terminal memory use, and idle renderer efficiency. _(PR
  [#345](https://github.com/nowledge-co/con-terminal/pull/345) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

### Fixed

**Windows**

- Changing the terminal font or its size now updates panes that are already
  open, including their cell metrics and shell geometry. _(PR
  [#346](https://github.com/nowledge-co/con-terminal/pull/346) by
  [@batkiz](https://github.com/batkiz))_

**macOS**

- Selecting terminal text copies it to the clipboard again, without weakening
  the permission gate for clipboard writes initiated by terminal programs.
  _(PR [#345](https://github.com/nowledge-co/con-terminal/pull/345) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.95` - 2026-09-06

### Fixed

**macOS**

- Restored `con-cli` and local automation connectivity by leaving shared
  control-socket parent directories such as `/tmp` untouched, while keeping
  Con-created runtime directories private. _(PR
  [#341](https://github.com/nowledge-co/con-terminal/pull/341) by
  [@Job28703](https://github.com/Job28703))_
- Terminal links now reject unsafe OSC 8 targets before opening a browser,
  while preserving supported web, mail, file, and SSH links. _(PR
  [#340](https://github.com/nowledge-co/con-terminal/pull/340) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_
- Terminal surfaces now pause before system sleep and resume only after the
  display topology has settled, avoiding the CoreVideo display-link hang
  observed when waking a Mac onto an external display. _(PR
  [#342](https://github.com/nowledge-co/con-terminal/pull/342) by
  [@wey-gu](https://github.com/wey-gu))_

---

## `v0.1.0-beta.94` - 2026-09-02

### Changed

**Windows and Linux**

- Terminal selection now uses libghostty-vt's canonical selection model,
  keeping drag, word, line, and scrollback selection behavior consistent with
  terminal state. _(PR
  [#338](https://github.com/nowledge-co/con-terminal/pull/338) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

### Fixed

**Windows**

- Mouse reporting now uses Ghostty's protocol encoder, improving wheel,
  button, modifier, coordinate, and alternate-scroll handling in terminal
  applications. _(PR
  [#339](https://github.com/nowledge-co/con-terminal/pull/339) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.93` - 2026-09-01

### Added

**macOS**

- SSH shell integration now supports Ghostty's `+ssh` wrapper through Con's
  bundle-local `con-cli`, including terminal environment forwarding and
  best-effort `xterm-ghostty` terminfo setup. If setup is unavailable, SSH
  continues with the standard `xterm-256color` terminal type. _(PR
  [#335](https://github.com/nowledge-co/con-terminal/pull/335) by
  [@wey-gu](https://github.com/wey-gu))_

**Windows and Linux**

- Terminal updates now consume incremental dirty-row changes, reducing
  unnecessary parser and renderer work during continuous output and window
  resizing. _(PR
  [#336](https://github.com/nowledge-co/con-terminal/pull/336) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Developer tools**

- Terminal execution now recognizes semantic shell prompt state on Windows and
  Linux when shell integration is available, improving completion detection
  for visible agent-run commands while retaining the existing fallback. _(PR
  [#328](https://github.com/nowledge-co/con-terminal/pull/328) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_
- Agent-run commands now report an unconfirmed result instead of claiming
  success when shell prompt integration disappears before completion can be
  verified. _(PR
  [#330](https://github.com/nowledge-co/con-terminal/pull/330) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_
- Portable terminal sessions now surface title, working-directory, bell,
  progress, notification, and clipboard effects consistently on Windows and
  Linux, with bounded payloads and conservative clipboard defaults. _(PR
  [#331](https://github.com/nowledge-co/con-terminal/pull/331) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_
- The control plane can now identify the foreground process group and PTY for
  macOS panes when the terminal backend supports those details. _(PR
  [#332](https://github.com/nowledge-co/con-terminal/pull/332) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_
- macOS release validation now checks the bundle-local SSH compatibility
  entry point in the app bundle, ZIP, and DMG before artifacts can be
  published. _(PR [#334](https://github.com/nowledge-co/con-terminal/pull/334)
  and PR [#337](https://github.com/nowledge-co/con-terminal/pull/337) by
  [@wey-gu](https://github.com/wey-gu))_

---

## `v0.1.0-beta.92` - 2026-08-31

### Fixed

**macOS**

- Improved IME composition rendering by keeping marked text, cursor
  suppression, underlining, and cell layout in the terminal renderer. _(PR
  [#326](https://github.com/nowledge-co/con-terminal/pull/326) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.91` - 2026-08-31

### Fixed

**macOS**

- Removed an unsupported Ghostty SSH terminfo helper invocation that could
  print a missing `Contents/MacOS/ghostty` error before SSH connections. SSH
  environment integration remains enabled. _(PR [#321](https://github.com/nowledge-co/con-terminal/pull/321) by [@wey-gu](https://github.com/wey-gu))_
- Restored automatic SSH terminfo setup by routing Ghostty's existing shell
  integration helper through the native `con-cli` implementation in the app
  bundle. _(PR [#323](https://github.com/nowledge-co/con-terminal/pull/323) by [@wey-gu](https://github.com/wey-gu))_

### Added

**Developer tools**

- Added the native `con-cli +ssh-cache` command for tracking remote hosts that
  already have Con's terminal definition installed. The cache stores host
  metadata only and provides stable exit codes for shell integration. _(PR [#322](https://github.com/nowledge-co/con-terminal/pull/322) by [@wey-gu](https://github.com/wey-gu))_

---

## `v0.1.0-beta.90` - 2026-08-30

### Added

**Linux**

- Con now works as an `xdg-terminal-exec` provider, so desktop launchers can
  open a requested directory or start a TUI with its arguments, title, and app
  identity preserved. The official installer, tarball, and Flatpak metadata
  advertise the same capabilities. _(PR
  [#317](https://github.com/nowledge-co/con-terminal/pull/317) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Linux**

- Matched the installed launcher icon name to Con's desktop application id, so
  launchers can resolve the correct icon and group windows consistently. Older
  release archives remain compatible with the installer. _(PR
  [#318](https://github.com/nowledge-co/con-terminal/pull/318) by
  [@wey-gu](https://github.com/wey-gu))_

---

## `v0.1.0-beta.89` - 2026-08-30

### Added

**Settings**

- Appearance now includes a selectable raccoon app-icon grid. On macOS the
  choice updates the Dock and Cmd-Tab image for the running app; Finder still
  uses the bundled icon. _(PR
  [#311](https://github.com/nowledge-co/con-terminal/pull/311) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**macOS**

- Refined trackpad scrolling in shell scrollback by preserving precise input
  deltas instead of applying an extra host-side speed multiplier. This keeps
  slow, fine-grained scrolling from feeling unexpectedly fast while leaving
  terminal applications' own scroll handling unchanged. _(PR
  [#308](https://github.com/nowledge-co/con-terminal/pull/308) by
  [@wey-gu](https://github.com/wey-gu))_

### Changed

**macOS**

- Added a subtle overlay scrollbar for terminal scrollback. It appears only
  when a pane has history beyond the visible screen, without changing the
  terminal's layout or transparency behavior. _(PR
  [#309](https://github.com/nowledge-co/con-terminal/pull/309) by
  [@wey-gu](https://github.com/wey-gu))_
- Clicking a scrollback scrollbar now also focuses its pane, so the next
  keyboard input goes to the pane the user is working with. _(PR
  [#310](https://github.com/nowledge-co/con-terminal/pull/310) by
  [@wey-gu](https://github.com/wey-gu))_

**Branding**

- Updated the company name shown in Con's About window, license, and Flatpak
  metadata to **Nowledge Labs, Inc.** Apple signing and notarization settings
  are unchanged. _(PR
  [#306](https://github.com/nowledge-co/con-terminal/pull/306) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Input Bar**

- Restored the UI typeface for natural-language Agent input and aligned its
  baseline with Smart and Shell modes. The mode control now also shows the
  configured shortcut for switching modes with the same keycaps used elsewhere
  in Con. _(PR
  [#307](https://github.com/nowledge-co/con-terminal/pull/307) by
  [@wey-gu](https://github.com/wey-gu))_

---

## `v0.1.0-beta.88` - 2026-08-28

### Added

**Settings**

- Added per-shortcut and global reset actions in Keyboard Shortcuts, so custom
  bindings can be restored without rebuilding the entire configuration. _(PR
  [#305](https://github.com/nowledge-co/con-terminal/pull/305) by
  [@zhangmo8](https://github.com/zhangmo8))_

### Fixed

**Updates and Releases**

- Improved release and update reliability when macOS, Linux, and Windows
  artifacts finish concurrently. Appcast publication now retries safely, and
  incomplete releases remain unpublished instead of being exposed to users.
  _(PR [#304](https://github.com/nowledge-co/con-terminal/pull/304) by
  [@wey-gu](https://github.com/wey-gu))_

**Settings**

- Fixed Shift disappearing from shortcut keycaps when macOS records the shifted
  character directly. _(PR
  [#305](https://github.com/nowledge-co/con-terminal/pull/305) by
  [@zhangmo8](https://github.com/zhangmo8))_

---

## `v0.1.0-beta.87` - 2026-08-27

### Added

**macOS**

- Added **Find in Terminal** with Cmd+F, match counts, next/previous
  navigation, and selection highlights backed by Ghostty's native terminal
  search. It is also available from the Edit menu, command palette, and
  configurable shortcuts. _(PR
  [#303](https://github.com/nowledge-co/con-terminal/pull/303) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

### Fixed

**Settings**

- Fixed the unsaved-changes confirmation flow for the Settings panel. Escape,
  Cmd+W, and clicking outside the panel now close it consistently when it is
  safe to do so, while preserving the option to keep editing, discard, or
  save changes. _(PR
  [#301](https://github.com/nowledge-co/con-terminal/pull/301) by
  [@zhangmo8](https://github.com/zhangmo8))_

**Terminal**

- Fixed terminal mouse interactions that begin inside a pane and end outside
  it. Con now completes the matching mouse release exactly once, including
  during focus changes and pane teardown, so selections and mouse-aware TUIs
  do not remain stuck. _(PR
  [#302](https://github.com/nowledge-co/con-terminal/pull/302) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

---

## `v0.1.0-beta.86` - 2026-08-27

### Added

**Windows, Linux**

- Added portable Kitty keyboard encoding, mediated clipboard paste, and
  bounded static image rendering while retaining each platform's native PTY
  and renderer. _(PR
  [#297](https://github.com/nowledge-co/con-terminal/pull/297) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Window Management**

- Added an option to keep a window open after its last tab is closed. When
  enabled, Con opens a fresh tab in that window instead of closing it. _(PR
  [#295](https://github.com/nowledge-co/con-terminal/pull/295) by
  [@zhangmo8](https://github.com/zhangmo8))_

---

## `v0.1.0-beta.85` - 2026-08-25

### Added

**macOS**

- Added native desktop notifications for terminal applications that emit OSC 9
  or OSC 777 sequences, including the first notification shown while Con asks
  for notification permission. _(PR
  [#290](https://github.com/nowledge-co/con-terminal/pull/290) by
  [@yyhhyyyyyy](https://github.com/yyhhyyyyyy))_

**Packaging**

- Added Flatpak packaging and automated AetherPak repository deployment to GitHub Pages (`https://con-releases.nowledge.co/flatpak`), supporting both `x86_64` and `aarch64` architectures. _(PR [#276](https://github.com/nowledge-co/con-terminal/pull/276) by [@abn](https://github.com/abn))_
- Added automatic container detection and host shell forwarding in the Linux PTY backend using `flatpak-spawn --host`. _(PR [#276](https://github.com/nowledge-co/con-terminal/pull/276) by [@abn](https://github.com/abn))_

### Fixed

**Linux**

- Fixed top bar window decorations to support drag-to-move across Linux window managers. _(PR [#276](https://github.com/nowledge-co/con-terminal/pull/276) by [@abn](https://github.com/abn))_

---

## `v0.1.0-beta.84` - 2026-08-13

### Added

**Editor**

- Added a read-only image viewer for local image files opened from the file
  tree, sidebar search, or drag-and-drop. Images fit the editor pane without
  entering text-edit mode, and oversized files show a safe placeholder instead
  of being decoded at full resolution; the guard checks both file size and
  declared image dimensions before previewing. _(PR
  [#270](https://github.com/nowledge-co/con-terminal/pull/270) by
  [@sunny0826](https://github.com/sunny0826))_

### Fixed

**Sidebar**

- Fixed sidebar rail icons and file-search result icons stretching when the
  window is compressed. The session rail now keeps controls fixed and scrolls
  the session list instead of shrinking icon boxes. _(PR
  [#272](https://github.com/nowledge-co/con-terminal/pull/272) by
  [@sunny0826](https://github.com/sunny0826))_

---

## `v0.1.0-beta.83` - 2026-08-11

### Fixed

**Terminal**

- Forward right-clicks to terminal apps that enabled mouse reporting, so TUI
  menus work as expected while Con's context menu still appears for ordinary
  shell right-clicks. _(PR
  [#266](https://github.com/nowledge-co/con-terminal/pull/266) by
  [@sunny0826](https://github.com/sunny0826))_
- Fixed shifted text input in macOS terminal applications such as LazyGit, so
  `Shift+P` reaches apps as uppercase `P` instead of triggering lowercase `p`
  actions. _(PR [#264](https://github.com/nowledge-co/con-terminal/pull/264) by
  [@Eric-Song-Nop](https://github.com/Eric-Song-Nop))_

---

## `v0.1.0-beta.82` - 2026-08-07

### Changed

**Markdown**

- Updated the Mermaid renderer and HTML parser stack used by rich Markdown so
  diagram and inline HTML previews stay aligned with current upstream fixes.
  _(PR [#263](https://github.com/nowledge-co/con-terminal/pull/263) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Sidebar**

- Fixed pinned sidebar tab clicks so selecting the active tab no longer
  collapses the panel, preserving drag reorder and double-click rename flows.
  _(PR [#261](https://github.com/nowledge-co/con-terminal/pull/261) by
  [@sunny0826](https://github.com/sunny0826))_
- Fixed vertical-tab hover cards so they render as workspace overlays, stay
  inside the window, and clear stale hover state when the rail is hidden. _(PR
  [#262](https://github.com/nowledge-co/con-terminal/pull/262) by
  [@sunny0826](https://github.com/sunny0826))_

---

## `v0.1.0-beta.81` - 2026-08-06

### Added

**Editor**

- Added a file-tree affordance to open files in a dedicated editor tab. The
  editor tab is reused for additional files, keeps terminal pane layouts
  untouched, and remains separate from the existing row-click behavior. _(PR
  [#257](https://github.com/nowledge-co/con-terminal/pull/257) by
  [@sunny0826](https://github.com/sunny0826))_

### Fixed

**Editor**

- Fixed Markdown preview alignment in wide editor panes: code blocks, tables,
  and Mermaid diagrams now share the centered content column instead of
  spanning the pane edge, and long code lines scroll horizontally. _(PR
  [#258](https://github.com/nowledge-co/con-terminal/pull/258) by
  [@sunny0826](https://github.com/sunny0826))_

---

## `v0.1.0-beta.80` - 2026-08-05

### Added

**Editor**

- Added an in-place Markdown preview for editor tabs, with live refresh,
  rendered tables, code blocks, math, Mermaid diagrams, common inline HTML,
  and local or remote images resolved from the document. _(PR
  [#254](https://github.com/nowledge-co/con-terminal/pull/254) by
  [@sunny0826](https://github.com/sunny0826))_

### Fixed

**Editor**

- Fixed Markdown preview layout in wide editor panes: blockquotes now wrap
  inside the preview column, and prose is centered instead of hugging the left
  edge. _(PR [#255](https://github.com/nowledge-co/con-terminal/pull/255) by
  [@sunny0826](https://github.com/sunny0826))_

---

## `v0.1.0-beta.79` - 2026-07-25

### Changed

**Agent**

- Updated Con's built-in agent to Rig 0.40 while preserving live responses,
  tool approvals, conversation history, and existing turn limits. The agent now
  follows Rig's published release instead of an interim source revision. _(PR
  [#250](https://github.com/nowledge-co/con-terminal/pull/250) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Providers**

- Fixed ChatGPT Subscription model discovery after the Codex model catalog
  started requiring an explicit client compatibility version. **Fetch Models**
  now loads the account's available catalog, including GPT-5.6 models where
  available, and the offline fallback includes the GPT-5.6 family. _(PR
  [#252](https://github.com/nowledge-co/con-terminal/pull/252) by
  [@wey-gu](https://github.com/wey-gu); reported in issue
  [#251](https://github.com/nowledge-co/con-terminal/issues/251) by
  [@zjp1997720](https://github.com/zjp1997720))_

---

## `v0.1.0-beta.78` - 2026-07-15

### Added

**Agent**

- Added **Ask AI** for terminal selections. Use the terminal context menu or
  the configurable shortcut to place selected output in the agent input as a
  fenced block. Assistant replies can also switch into selectable-text mode,
  and thinking or tool-output details now have their own copy controls. _(PR
  [#248](https://github.com/nowledge-co/con-terminal/pull/248) by
  [@hhh2210](https://github.com/hhh2210))_

### Changed

**Providers**

- Made ChatGPT Subscription ready on first launch for users already signed in
  to Codex. Con now imports the compatible Codex auth cache during config load,
  chooses ChatGPT only when the provider is still an implicit, unconfigured
  default, and uses GPT-5.5 as the default ChatGPT model. Explicit provider and
  model choices remain unchanged. _(PR
  [#245](https://github.com/nowledge-co/con-terminal/pull/245) by
  [@hhh2210](https://github.com/hhh2210))_
- Updated the offline OpenAI model list with current GPT-5.5 and GPT-5.4
  options, while retaining supported o3 and GPT-4.1 models. These choices stay
  available when a compatible endpoint returns an incomplete model catalog.
  _(PR [#246](https://github.com/nowledge-co/con-terminal/pull/246) by
  [@dongshunyao](https://github.com/dongshunyao))_

### Fixed

**Agent**

- Fixed ChatGPT Subscription auth becoming stale after Codex rotates its
  credentials. Con refreshes imported credentials without overwriting a cache
  refreshed locally, clears stale state before manual reauthorization, and
  keeps the model picker focused on models available to subscription accounts.
  _(PR [#244](https://github.com/nowledge-co/con-terminal/pull/244) by
  [@hhh2210](https://github.com/hhh2210))_

**Chat**

- Fixed code-block copy feedback leaking between messages. Each copy control
  now keeps independent state, including code blocks nested inside lists and
  blockquotes. _(PR
  [#247](https://github.com/nowledge-co/con-terminal/pull/247) by
  [@hhh2210](https://github.com/hhh2210))_

---

## `v0.1.0-beta.77` - 2026-06-08

### Added

**Agent**

- Added Codex ChatGPT auth-cache import support so the built-in agent can
  reuse an existing authenticated Codex session instead of requiring a separate
  credential setup path. _(PR
  [#223](https://github.com/nowledge-co/con-terminal/pull/223) by
  [@hhh2210](https://github.com/hhh2210))_

### Changed

**Input Bar**

- Made multiline command input grow dynamically with its contents and stay
  readable while editing longer commands. _(PR
  [#235](https://github.com/nowledge-co/con-terminal/pull/235) by
  [@frostming](https://github.com/frostming), PR
  [#241](https://github.com/nowledge-co/con-terminal/pull/241) by
  [@sundy-li](https://github.com/sundy-li))_

### Fixed

**Agent**

- Prevented interactive agent-CLI panes from getting stuck behind prompt-wait
  detection that should only apply to shell-style panes. _(PR
  [#240](https://github.com/nowledge-co/con-terminal/pull/240) by
  [@Job28703](https://github.com/Job28703))_

**Providers**

- Fixed stale provider activation after credentials are cleared, so removed
  credentials no longer leave a provider looking usable in the UI. _(PR
  [#228](https://github.com/nowledge-co/con-terminal/pull/228) by
  [@tao12345666333](https://github.com/tao12345666333))_

**Terminal**

- Fixed Quick Terminal IME targeting on macOS so marked text and committed IME
  input route to the active terminal pane reliably. _(PR
  [#237](https://github.com/nowledge-co/con-terminal/pull/237) by
  [@sundy-li](https://github.com/sundy-li))_
- Improved terminal recovery when child processes exit or SSH sessions
  disconnect, keeping terminal state transitions aligned with the visible pane
  lifecycle. _(PR
  [#234](https://github.com/nowledge-co/con-terminal/pull/234) by
  [@frostming](https://github.com/frostming))_

---

## `v0.1.0-beta.76` - 2026-05-14

### Changed

**Sidebar**

- Polished the Files/Search sidebar controls, file-tree hover treatment, and
  dark-mode chrome affordances so sidebar tools stay readable without adding
  extra visual weight. _(PR
  [#215](https://github.com/nowledge-co/con-terminal/pull/215) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Build**

- Hardened Windows and Linux libghostty-vt builds against transient Zig package
  fetch failures during both `zig build -h` probing and the actual VT build, so
  release builds retry after prewarming Zig's package cache instead of
  misreporting a package-fetch error as a missing libghostty-vt build knob.
  _(PR [#215](https://github.com/nowledge-co/con-terminal/pull/215) by
  [@wey-gu](https://github.com/wey-gu))_

**Sidebar**

- Fixed a sidebar hover performance regression by keeping file-tree hover state
  on stable row elements and explicitly occluding sidebar surfaces from the
  embedded terminal underneath. _(PR
  [#215](https://github.com/nowledge-co/con-terminal/pull/215) by
  [@wey-gu](https://github.com/wey-gu))_

**Settings**

- Corrected the Settings unsaved-state colors in light and dark themes so the
  warning status uses the semantic warning color instead of the foreground color
  intended for text on warning backgrounds. _(PR
  [#215](https://github.com/nowledge-co/con-terminal/pull/215) by
  [@wey-gu](https://github.com/wey-gu))_

---

## `v0.1.0-beta.75` - 2026-05-13

### Fixed

**macOS**

- Changed the default Next/Previous Surface shortcuts from
  `Cmd+Option+]` / `Cmd+Option+[` to `Cmd+Control+]` / `Cmd+Control+[`
  because macOS resolves Option+bracket to punctuation before Con can receive
  it as a shortcut. Existing configs with exactly the old default values are
  migrated on load. _(Issue
  [#211](https://github.com/nowledge-co/con-terminal/issues/211), PR
  [#214](https://github.com/nowledge-co/con-terminal/pull/214) by
  [@wey-gu](https://github.com/wey-gu))_
- Fixed macOS IME commits in Ghostty terminal panes so Chinese/Pinyin and
  WeChat IME text repaints immediately, candidate windows stay anchored to the
  current cursor bounds, and marked preedit text is rendered at the terminal
  cursor. _(Issue
  [#210](https://github.com/nowledge-co/con-terminal/issues/210), PR
  [#213](https://github.com/nowledge-co/con-terminal/pull/213) by
  [@sundy-li](https://github.com/sundy-li))_

---

## `v0.1.0-beta.74` - 2026-05-13

### Changed

**Linux**

- Polished the Linux integrated titlebar and terminal surface so one-tab and
  multi-tab windows keep consistent titlebar controls, sidebar actions remain
  reachable from the chrome, X11 rounded corners match tiled/free-corner states
  more closely, and transparent terminal panes avoid double-tinted backgrounds.
  _(PR [#203](https://github.com/nowledge-co/con-terminal/pull/203) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Sidebar**

- In vertical tabs mode, creating or duplicating a tab while the left sidebar is
  hidden now reveals the compact tab rail, keeping existing tabs visible without
  opening the Files/Search drawer or the full session panel. _(PR
  [#212](https://github.com/nowledge-co/con-terminal/pull/212) by
  [@wey-gu](https://github.com/wey-gu))_

**Terminal**

- Hardened startup environment handling so terminals launched from wrapper
  shells do not inherit Conductor's temporary zsh integration directory as
  their own `ZDOTDIR`, preserving the user's normal prompt and shell rc loading.
  _(PR [#212](https://github.com/nowledge-co/con-terminal/pull/212) by
  [@wey-gu](https://github.com/wey-gu))_

---

## `v0.1.0-beta.73` - 2026-05-13

### Fixed

**Agent**

- Kept the model picker within the agent-panel header so its options no longer
  push the other controls out of view. _(PR
  [#209](https://github.com/nowledge-co/con-terminal/pull/209) by
  [@wey-gu](https://github.com/wey-gu))_

**Terminal**

- Improved terminal input responsiveness by keeping normal keypresses out of
  workspace focus-change handling, making input-bar pane metadata sync
  idempotent, reasserting the active input target when returning to a Con
  window from another app, and moving skill discovery filesystem work off the
  render path. _(PR
  [#208](https://github.com/nowledge-co/con-terminal/pull/208) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.72` - 2026-05-13

### Changed

**Sidebar**

- New installs and configs that omit `appearance.tabs_orientation` now default
  to vertical tabs. Explicit `tabs_orientation = "horizontal"` configs still
  keep the horizontal top tab strip. _(PR
  [#205](https://github.com/nowledge-co/con-terminal/pull/205) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Build**

- Made the macOS libghostty build retry path prefetch Zig package
  dependencies into the same global cache used by the retry build, and use
  shallow git fetches for git-backed Zig packages, so transient Zig package
  fetch failures are less likely to block local or CI builds. _(PR
  [#204](https://github.com/nowledge-co/con-terminal/pull/204) by
  [@sundy-li](https://github.com/sundy-li))_

## `v0.1.0-beta.71` - 2026-05-12

### Added

**Editor**

- Added the first built-in code editor surface, with editable multi-file editor
  panes, file-tree and search panels in the left sidebar, syntax highlighting,
  basic diagnostics, save/undo/selection support, and editor panes that
  participate in the existing split-pane flow. _(PR
  [#179](https://github.com/nowledge-co/con-terminal/pull/179) by
  [@sundy-li](https://github.com/sundy-li))_

### Fixed

**Sidebar**

- Restored vertical tabs inside the left sidebar and brought back full sidebar
  hide/unhide behavior. `appearance.tabs_orientation` again controls horizontal
  vs. vertical tabs, and Files/Search now opens as a lightweight drawer instead
  of a permanent second sidebar beside vertical tabs. Follow-up normalization
  made Files/Search and sessions one left-sidebar system, so the active panel
  sits beside the tool/session rail instead of overlaying terminal content, uses
  the same total width as the unfolded session list, and folds cleanly back to
  the rail from any active panel. _(PR
  [#194](https://github.com/nowledge-co/con-terminal/pull/194) by
  [@wey-gu](https://github.com/wey-gu), PR
  [#200](https://github.com/nowledge-co/con-terminal/pull/200) by
  [@wey-gu](https://github.com/wey-gu), PR
  [#201](https://github.com/nowledge-co/con-terminal/pull/201) by
  [@wey-gu](https://github.com/wey-gu))_
- Added first-class Files and Search Files commands, menu items, command
  palette entries, editable keybindings, and defaults (`Cmd+Option+E` for
  Files on macOS, `Ctrl+Shift+E` for Files on Windows/Linux, and
  `Cmd/Ctrl+Shift+F` for Search). Search Files focuses the search query
  immediately. _(PR
  [#201](https://github.com/nowledge-co/con-terminal/pull/201) by
  [@wey-gu](https://github.com/wey-gu))_

**Editor**

- Closing the last file in an editor-only pane now returns the tab to a terminal
  instead of leaving an empty editor surface behind. _(PR
  [#201](https://github.com/nowledge-co/con-terminal/pull/201) by
  [@wey-gu](https://github.com/wey-gu))_
- Softened inactive editor and pane titles so unfocused file/editor chrome no
  longer renders with a heavy outlined look. _(PR
  [#201](https://github.com/nowledge-co/con-terminal/pull/201) by
  [@wey-gu](https://github.com/wey-gu))_

**macOS**

- Bundled Ghostty's compiled `xterm-ghostty` terminfo database inside the macOS
  app, so release builds can use the same terminal capabilities as local
  `cargo run` builds. The macOS verifier now fails the release if the terminfo
  entry is missing. _(PR
  [#195](https://github.com/nowledge-co/con-terminal/pull/195) by
  [@sundy-li](https://github.com/sundy-li))_

**Tabs**

- Fixed vertical tab titles so changing directories clears stale AI-generated
  labels immediately and ignores late summary responses for the previous
  directory. _(PR
  [#192](https://github.com/nowledge-co/con-terminal/pull/192) by
  [@iknowu10](https://github.com/iknowu10))_

### Changed

**Workspace**

- Replaced vertical tabs with an always-visible left activity rail and a
  collapsible Files/Search panel while keeping horizontal tabs as the tab
  surface. Existing `toggle_vertical_tabs` keybindings and
  `vertical_tabs_width` session values are accepted as compatibility aliases.
  _(PR [#179](https://github.com/nowledge-co/con-terminal/pull/179) by
  [@sundy-li](https://github.com/sundy-li))_

**Docs**

- Added shell-integration troubleshooting to the install guide, with manual
  zsh, bash, and fish fallback snippets for users whose startup files prevent
  Ghostty's auto-injection from loading. _(PR
  [#187](https://github.com/nowledge-co/con-terminal/pull/187) by
  [@iknowu10](https://github.com/iknowu10))_

## `v0.1.0-beta.70` - 2026-05-12

### Fixed

**AI Providers**

- Fixed MiniMax, Moonshot, and Z.AI provider settings so switching a provider
  between OpenAI-compatible and Anthropic protocol modes preserves the intended
  endpoint preset. Domestic/China base URLs no longer fall back to the global
  endpoint after saving and reopening Settings. _(Issue
  [#178](https://github.com/nowledge-co/con-terminal/issues/178), PR
  [#189](https://github.com/nowledge-co/con-terminal/pull/189) by
  [@wey-gu](https://github.com/wey-gu))_
- OpenAI Compatible providers can now be saved and used without an API key, so
  local services such as OMLX do not require a fake `sk-...` credential just to
  pass Settings validation. Explicit keys and env-var credentials still work
  for hosted endpoints. _(Issue
  [#147](https://github.com/nowledge-co/con-terminal/issues/147), PR
  [#189](https://github.com/nowledge-co/con-terminal/pull/189) by
  [@wey-gu](https://github.com/wey-gu))_

**UI**

- Fixed UI font-size scaling in terminal-adjacent chrome: the bottom input bar,
  agent panel messages, and run-trace cards now follow the Appearance → UI Size
  setting instead of staying at small fixed system sizes. _(Issue
  [#190](https://github.com/nowledge-co/con-terminal/issues/190), PR
  [#191](https://github.com/nowledge-co/con-terminal/pull/191) by
  [@wey-gu](https://github.com/wey-gu), reported by
  [@leek_ed](https://x.com/leek_ed))_

**macOS**

- Set `GHOSTTY_RESOURCES_DIR` from the installed app bundle when the build-time
  Ghostty resources path is unavailable, so manual shell-integration source
  fallbacks work in release builds as well as `cargo run` builds. _(PR
  [#188](https://github.com/nowledge-co/con-terminal/pull/188) by
  [@wey-gu](https://github.com/wey-gu), following PR
  [#187](https://github.com/nowledge-co/con-terminal/pull/187) by
  [@iknowu10](https://github.com/iknowu10))_

## `v0.1.0-beta.69` - 2026-05-11

### Added

**macOS**

- Added the standard <kbd>⌘</kbd><kbd>M</kbd> shortcut and Window menu action
  for minimizing Con windows, including terminal-focused windows. _(PR
  [#175](https://github.com/nowledge-co/con-terminal/pull/175) by
  [@chenghuzi](https://github.com/chenghuzi))_

**Developer Experience**

- Added a mise-pinned contributor toolchain for Rust, Zig, and CMake, and
  updated the hacking guide so new contributors can bootstrap the exact
  supported build tools with `mise install` before running the usual checks.
  _(Issue [#174](https://github.com/nowledge-co/con-terminal/issues/174), PR
  [#183](https://github.com/nowledge-co/con-terminal/pull/183) by
  [@tao12345666333](https://github.com/tao12345666333))_

### Changed

**Windows**

- Improved the default Windows terminal pane presentation with a small content
  inset and native-edge caption alignment, so the prompt no longer sits flush
  against the window edge, the inset gutter matches the terminal background,
  and the close button reaches the right edge of the titlebar. _(Issues
  [#131](https://github.com/nowledge-co/con-terminal/issues/131) and
  [#34](https://github.com/nowledge-co/con-terminal/issues/34), PR
  [#169](https://github.com/nowledge-co/con-terminal/pull/169) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Keyboard Shortcuts**

- Fixed shortcut lifecycle issues in Settings: changed shortcuts now apply
  immediately without restarting Con, duplicate assignments are blocked with a
  clear conflict warning, and the command palette shortcut now refocuses the
  palette instead of getting stuck when pressed repeatedly while modifiers are
  held. _(Issue
  [#182](https://github.com/nowledge-co/con-terminal/issues/182), PR
  [#186](https://github.com/nowledge-co/con-terminal/pull/186) by
  [@wey-gu](https://github.com/wey-gu))_

**Panes**

- Fixed pane-local surface tab strips so they use the same themed chrome
  backing as split-pane title bars instead of leaking transparent window
  content, and tightened their spacing, typography, and active/hover states.
  _(PR [#184](https://github.com/nowledge-co/con-terminal/pull/184) by
  [@wey-gu](https://github.com/wey-gu))_

**Windows, macOS, and Linux**

- New windows opened from an existing Con window now inherit the focused
  terminal's current directory instead of falling back to the shell default
  home directory. _(PR
  [#185](https://github.com/nowledge-co/con-terminal/pull/185) by
  [@iknowu10](https://github.com/iknowu10))_

**Windows**

- Improved Windows CJK rendering by anchoring fallback CJK glyphs to the
  terminal cell baseline, drawing East Asian text through a medium-weight
  DirectWrite format, and applying only a moderate CJK-specific grayscale
  contrast boost. This reduces vertical drift and thin-looking Chinese strokes
  without over-darkening Latin text or Nerd-Font prompt icons. _(Issues
  [#124](https://github.com/nowledge-co/con-terminal/issues/124),
  [#78](https://github.com/nowledge-co/con-terminal/issues/78), and
  [#34](https://github.com/nowledge-co/con-terminal/issues/34), PR
  [#169](https://github.com/nowledge-co/con-terminal/pull/169) by
  [@wey-gu](https://github.com/wey-gu))_
- Raised the Windows alternate-screen background opacity floor for full-screen
  TUIs such as htop and vim to a solid app canvas, so their default-background
  screens match Windows Terminal/Ghostty instead of compositing with shell
  content underneath. Ordinary shell panes still keep the configured terminal
  glass effect. _(Issue [#34](https://github.com/nowledge-co/con-terminal/issues/34),
  PR [#169](https://github.com/nowledge-co/con-terminal/pull/169) by
  [@wey-gu](https://github.com/wey-gu))_
- Polished Windows and Linux caption-button hover states so minimize and
  maximize/restore give visible feedback instead of only the close button
  feeling interactive. _(Issues
  [#18](https://github.com/nowledge-co/con-terminal/issues/18) and
  [#34](https://github.com/nowledge-co/con-terminal/issues/34), PR
  [#169](https://github.com/nowledge-co/con-terminal/pull/169) by
  [@wey-gu](https://github.com/wey-gu))_
- Stopped stale Windows terminal frames from stretching while panes close,
  split, or resize, so existing terminal content no longer appears briefly
  zoomed before the next renderer frame arrives, and covered newly exposed
  stale-frame gaps with the terminal background instead of leaking transparent
  window content. _(Issue
  [#34](https://github.com/nowledge-co/con-terminal/issues/34), PR
  [#169](https://github.com/nowledge-co/con-terminal/pull/169) by
  [@wey-gu](https://github.com/wey-gu))_
- Fixed restored Windows sessions so the saved working directory remains the
  ConPTY launch/current-directory fallback until shell integration reports a
  newer path. Con now also installs a lightweight PowerShell/pwsh prompt hook
  that emits cwd updates, so restored Windows sessions follow directory
  changes made after startup; the portable VT wrapper now captures OSC 7
  directly because libghostty-vt's terminal-only stream intentionally ignores
  cwd reports. _(Issue
  [#34](https://github.com/nowledge-co/con-terminal/issues/34), PR
  [#169](https://github.com/nowledge-co/con-terminal/pull/169) by
  [@wey-gu](https://github.com/wey-gu))_

**Windows and Linux**

- Tightened portable terminal chrome coverage so pane dividers, vertical-tab
  edges, input bar motion, and agent-panel drag/show/hide transitions use
  terminal-colored seam covers and terminal-matched backing instead of
  transparent hit areas that could leak the desktop/window backdrop during fast
  movement. _(Issues
  [#18](https://github.com/nowledge-co/con-terminal/issues/18) and
  [#34](https://github.com/nowledge-co/con-terminal/issues/34), PR
  [#169](https://github.com/nowledge-co/con-terminal/pull/169) by
  [@wey-gu](https://github.com/wey-gu))_
- Matched macOS terminal behavior on the portable backends: when a user has
  scrolled back and then types or pastes input, the viewport now returns to the
  live prompt instead of leaving the terminal parked in history. _(Issues
  [#18](https://github.com/nowledge-co/con-terminal/issues/18) and
  [#34](https://github.com/nowledge-co/con-terminal/issues/34), PR
  [#169](https://github.com/nowledge-co/con-terminal/pull/169) by
  [@wey-gu](https://github.com/wey-gu))_
- Fixed terminal selection copy semantics on the portable backends:
  `Ctrl+C` now copies and clears the current selection when text is selected,
  while still sending interrupt when nothing is selected. The Linux preview
  also now supports left-drag text selection in the terminal pane and clears
  stale highlights when fresh terminal output replaces the grid. _(Issues
  [#177](https://github.com/nowledge-co/con-terminal/issues/177),
  [#18](https://github.com/nowledge-co/con-terminal/issues/18), and
  [#34](https://github.com/nowledge-co/con-terminal/issues/34), PR
  [#169](https://github.com/nowledge-co/con-terminal/pull/169) by
  [@wey-gu](https://github.com/wey-gu))_
- Made portable terminal selections scrollback-stable: when the viewport moves
  while text is selected, the highlight now remains attached to the selected
  terminal content instead of staying pinned to the same screen rows. _(Issues
  [#18](https://github.com/nowledge-co/con-terminal/issues/18) and
  [#34](https://github.com/nowledge-co/con-terminal/issues/34), PR
  [#169](https://github.com/nowledge-co/con-terminal/pull/169) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.68` - 2026-05-09

### Added

**Developer Experience**

- Added `con-test`, a sqllogictest-style E2E runner for driving real Con
  sessions through `con-cli`, with inline match modes, rewrite support, macOS
  E2E CI, and initial control-plane coverage for system, tab, pane, workspace,
  and agent-panel flows. _(PR
  [#170](https://github.com/nowledge-co/con-terminal/pull/170) by
  [@sundy-li](https://github.com/sundy-li), PR
  [#173](https://github.com/nowledge-co/con-terminal/pull/173) by
  [@sundy-li](https://github.com/sundy-li))_

**Agent and Settings**

- Added control-plane commands for opening the agent panel for a request and
  reading panel state, plus `[network]` proxy settings that can override or
  clear shell-inherited `HTTP_PROXY` / `HTTPS_PROXY` values. _(PR
  [#173](https://github.com/nowledge-co/con-terminal/pull/173) by
  [@sundy-li](https://github.com/sundy-li))_

### Changed

**Panes**

- Refined split-pane chrome so the active pane gets a compact accent-colored
  dot and pane title bars use the theme title-bar surface instead of
  transparency, keeping them readable over translucent windows. _(PR
  [#173](https://github.com/nowledge-co/con-terminal/pull/173) by
  [@sundy-li](https://github.com/sundy-li), PR
  [#176](https://github.com/nowledge-co/con-terminal/pull/176) by
  [@sundy-li](https://github.com/sundy-li))_

**Docs**

- Added the code editor integration design for the activity bar, file tree,
  and editor area layout that will host future editor work.

### Fixed

**Startup Environment**

- macOS and Linux GUI launches now inherit the user's login-shell environment
  before applying Con config, so PATH, language toolchains, and proxy variables
  match terminal-launched sessions more closely. _(PR
  [#173](https://github.com/nowledge-co/con-terminal/pull/173) by
  [@sundy-li](https://github.com/sundy-li))_

## `v0.1.0-beta.67` - 2026-05-08

### Fixed

**Tabs and Panes**

- New panes created by Con's agent/control plane now inherit the focused pane's
  working directory, and new tabs inherit the active terminal's restored working
  directory instead of dropping back to the shell default. _(Issue
  [#171](https://github.com/nowledge-co/con-terminal/issues/171), PR
  [#172](https://github.com/nowledge-co/con-terminal/pull/172) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.66` - 2026-05-08

### Changed

**Settings**

- Matched the standalone Settings window titlebar to Con's main macOS window
  chrome while leaving the existing Windows and Linux settings-window frame
  behavior unchanged. _(PR
  [#166](https://github.com/nowledge-co/con-terminal/pull/166) by
  [@wey-gu](https://github.com/wey-gu))_

**Docs**

- Added the Quick Terminal screenshot to the user guide and screenshot gallery,
  credited its original contributor, and linked the hosted docs, changelog, and
  `llms.txt` agent index from the README. _(PR
  [#167](https://github.com/nowledge-co/con-terminal/pull/167) by
  [@wey-gu](https://github.com/wey-gu); Quick Terminal was introduced in PR
  [#135](https://github.com/nowledge-co/con-terminal/pull/135) by
  [@sundy-li](https://github.com/sundy-li))_

### Fixed

**Tabs and Panes**

- Preserved user-assigned tab accent colors across inactive tabs, vertical tab
  entries, and split-pane title bars at lower emphasis, and shortened pane
  titles to the final path component on Unix and Windows-style paths. _(PR
  [#168](https://github.com/nowledge-co/con-terminal/pull/168) by
  [@sundy-li](https://github.com/sundy-li))_

## `v0.1.0-beta.65` - 2026-05-07

### Added

**Tabs**

- Added tab context actions for Rename, Duplicate Tab, Close Tab, Close Other
  Tabs, Close Tabs to the Right, and per-tab accent colors across the horizontal
  tab strip and vertical sidebar. Duplicate Tab now preserves the full pane
  layout and each pane's working directory. _(PR
  [#162](https://github.com/nowledge-co/con-terminal/pull/162) by
  [@sundy-li](https://github.com/sundy-li))_
- Improved horizontal and vertical tab drag reordering with live drop previews
  and safer bounds handling, so fast drags clear stale drop targets instead of
  accidentally reordering after the cursor leaves the tab area. _(PR
  [#162](https://github.com/nowledge-co/con-terminal/pull/162) by
  [@sundy-li](https://github.com/sundy-li))_

### Changed

**Docs**

- Clarified official install paths versus community package-manager paths,
  including AUR `con-bin` maintainer credit for `czyt`, Scoop bucket credit for
  `EFLKumo`, and screenshot placement across the public docs. _(PR
  [#164](https://github.com/nowledge-co/con-terminal/pull/164) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**macOS**

- Fixed the remaining Intel Mac live-resize flash by ensuring Con no longer
  forces a synchronous Ghostty Metal draw before AppKit has committed the
  hosted surface's final layer bounds for that resize frame. _(Issue
  [#70](https://github.com/nowledge-co/con-terminal/issues/70), PR
  [#163](https://github.com/nowledge-co/con-terminal/pull/163) by
  [@wey-gu](https://github.com/wey-gu))_

**Windows**

- Fixed continuously updating TUIs such as Codex, `top`, `watch`, and `btop`
  freezing until the next click or key press. The Windows renderer now drains
  completed staging frames under sustained output, caps fallback presentation at
  the display cadence, and schedules the final catch-up frame when output stops.
  _(PR [#116](https://github.com/nowledge-co/con-terminal/pull/116) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.64` - 2026-05-07

### Added

**macOS**

- Enabled Ghostty SSH shell-integration features for macOS terminal sessions,
  so remote SSH hosts can receive `xterm-ghostty` terminfo and terminal
  environment hints while Con still preserves its own cursor-style setting. _(PR [#159](https://github.com/nowledge-co/con-terminal/pull/159) by [@chenghuzi](https://github.com/chenghuzi))_

**Panes**

- Added pane title bars for split layouts, with direct close and fullscreen
  controls on each pane. _(PR [#149](https://github.com/nowledge-co/con-terminal/pull/149) by [@sundy-li](https://github.com/sundy-li))_
- Added pane title-bar dragging. Drag a pane title to rearrange split panes, or
  drop it into the tab strip to promote that pane into its own tab. _(PR [#149](https://github.com/nowledge-co/con-terminal/pull/149) by [@sundy-li](https://github.com/sundy-li))_
- Added an Appearance setting to hide pane title bars when you want the
  sparsest terminal-only layout. _(PR [#149](https://github.com/nowledge-co/con-terminal/pull/149) by [@sundy-li](https://github.com/sundy-li))_

**Tabs**

- Kept vertical tab rows the same height while a new tab's subtitle loads, so
  neighboring tabs no longer jump. _(PR
  [#154](https://github.com/nowledge-co/con-terminal/pull/154) by
  [@chenghuzi](https://github.com/chenghuzi))_

### Fixed

**macOS**

- Kept the selected cursor shape visible at shell prompts rather than letting
  Ghostty's shell integration replace it with a bar. _(PR
  [#155](https://github.com/nowledge-co/con-terminal/pull/155) by
  [@chenghuzi](https://github.com/chenghuzi))_
- Fixed embedded Ghostty surface scale sync when moving a window between Retina
  and non-Retina displays. Existing panes now update display id, backing scale,
  layer scale, and pixel size together instead of keeping stale cell metrics. _(PR [#150](https://github.com/nowledge-co/con-terminal/pull/150) by [@chenghuzi](https://github.com/chenghuzi))_
- Fixed a live-resize flash regression on Intel Macs by committing embedded
  Ghostty backing size before moving the AppKit surface hierarchy, avoiding a
  one-frame mismatch between the Metal surface and terminal framebuffer. _(PR [#152](https://github.com/nowledge-co/con-terminal/pull/152) by [@wey-gu](https://github.com/wey-gu))_

**Windows, Linux**

- Fixed terminal `Ctrl+<punctuation>` C0 chords such as `Ctrl+]`, `Ctrl+/`,
  `Ctrl+@`, and `Ctrl+Space`, so tmux prefixes like `set -g prefix C-]` now
  send the expected control byte instead of being dropped or typed literally.
  The surface control API also accepts legacy `ctrl-2..8` aliases for
  automation, while interactive `Ctrl+1..9` remains reserved for tab switching
  on Windows and Linux. _(PR [#156](https://github.com/nowledge-co/con-terminal/pull/156) by [@wey-gu](https://github.com/wey-gu))_

**Panes**

- Fixed pane-drag preview cleanup so canceled or completed drags do not leave a
  stale tab-promotion preview behind. _(PR [#149](https://github.com/nowledge-co/con-terminal/pull/149) by [@sundy-li](https://github.com/sundy-li))_
- Fixed pane reordering so only true direct-sibling no-op moves are ignored;
  cross-subtree moves now land in the requested split position. _(PR [#149](https://github.com/nowledge-co/con-terminal/pull/149) by [@sundy-li](https://github.com/sundy-li))_

**Developer Experience**

- Made the portable CI Zig installer retry against Con's mirror if the primary
  Zig download fails. _(PR [#149](https://github.com/nowledge-co/con-terminal/pull/149) by [@sundy-li](https://github.com/sundy-li))_

## `v0.1.0-beta.63` - 2026-05-06

### Added

**macOS**

- Added **Quick Terminal** to the command palette on macOS, matching the View
  menu entry so it can be opened while Con is frontmost even when the global
  hotkey is disabled. _(PR [#146](https://github.com/nowledge-co/con-terminal/pull/146) by [@wey-gu](https://github.com/wey-gu))_

### Fixed

**macOS**

- Fixed pane-local surface geometry drift that could make TUI output appear
  clipped after switching between surfaces or changing pane layouts. Activating
  a surface now revalidates Ghostty's embedded terminal size against the
  current pane before exposing it. _(PR [#146](https://github.com/nowledge-co/con-terminal/pull/146) by [@wey-gu](https://github.com/wey-gu))_

**Linux**

- Fixed Linux preview terminal rows wrapping like prose in split panes. Rows now
  stay on one fixed terminal line and clip at the pane edge, which prevents TUI
  layouts from reflowing into later rows. _(PR
  [#143](https://github.com/nowledge-co/con-terminal/pull/143) by
  [@sundy-li](https://github.com/sundy-li))_

### Changed

**Developer Experience**

- Added low-noise macOS surface geometry diagnostics behind
  `CON_GHOSTTY_PROFILE`, so reproduced pane/surface clipping reports can include
  a log file and `con-cli surfaces list` snapshot without requiring a special
  debug build. _(PR [#146](https://github.com/nowledge-co/con-terminal/pull/146) by [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.62` - 2026-05-05

### Added

**macOS**

- Added Quick Terminal, an optional macOS-only floating terminal window that
  slides down from the active screen, keeps its live tabs/panes while hidden,
  and can return focus to the app you were using before it appeared. It is off
  by default; enable it in Settings -> Keys and use Cmd-Backslash or your chosen
  shortcut. _(PR [#135](https://github.com/nowledge-co/con-terminal/pull/135)
  by [@sundy-li](https://github.com/sundy-li))_
- Added public Quick Terminal documentation covering setup, hide/show behavior,
  live state, destruction, and the difference from Summon / Hide Con.
- Added **New Window** to the macOS Dock menu, so right-clicking the Dock icon
  can open a fresh Con window without first focusing an existing one. _(PR
  [#138](https://github.com/nowledge-co/con-terminal/pull/138) by
  [@sundy-li](https://github.com/sundy-li))_

**Tabs**

- Added Shift-Command-B on macOS and Control-Alt-B on Windows and Linux to
  collapse or expand the vertical tab sidebar. The action is also in the
  command palette and can be remapped. _(PR
  [#141](https://github.com/nowledge-co/con-terminal/pull/141) by
  [@sundy-li](https://github.com/sundy-li))_

**Linux**

- Set the window app ID so Wayland and X11 desktops group Con windows with
  their launcher. _(PR
  [#137](https://github.com/nowledge-co/con-terminal/pull/137) by
  [@jenningsloy318](https://github.com/jenningsloy318))_
- Added Arch Linux installation guidance. _(PR
  [#136](https://github.com/nowledge-co/con-terminal/pull/136) by
  [@czyt](https://github.com/czyt))_

**Developer Experience**

- Added a cross-platform `justfile` for common build, run, test, release,
  install, and cleanup flows. The default recipes now dispatch through the
  Windows-safe `cargo w*` aliases when needed while staying simple on macOS and
  Linux. _(PR [#138](https://github.com/nowledge-co/con-terminal/pull/138) by
  [@sundy-li](https://github.com/sundy-li))_
- Kept project-local `.con/workspace.toml` profiles commit-friendly. Con still
  treats private runtime state separately, while generated layout profiles can
  live with the project when a team wants to share them.

### Changed

**Settings**

- Shortcut recording now temporarily suspends macOS global hotkeys and restores
  the previously active persisted shortcuts when recording is canceled, saved,
  or dismissed.

## `v0.1.0-beta.61` - 2026-05-05

### Added

**Tabs**

- Added inline rename for horizontal tabs. Double-click a tab title to edit it
  in place, with focus-time select-all, Enter/blur save, and Escape cancel.
  _(PR [#132](https://github.com/nowledge-co/con-terminal/pull/132) by
  [@sundy-li](https://github.com/sundy-li))_
- Added browser-style drag reorder for horizontal tabs, including left/right
  drop slots and a real trailing drop target after the last tab. _(PR
  [#132](https://github.com/nowledge-co/con-terminal/pull/132) by
  [@sundy-li](https://github.com/sundy-li))_

### Fixed

**Tabs**

- Made sidebar and horizontal tab rename lifecycles consistent: unchanged
  rename blur restores terminal focus without pinning smart AI/SSH/CWD labels,
  while real edits still persist as explicit user names. _(PR
  [#132](https://github.com/nowledge-co/con-terminal/pull/132) by
  [@sundy-li](https://github.com/sundy-li))_
- Prevented Escape-cancelled rename editors from committing through delayed blur
  events, even if the user immediately reopens rename on the same tab. _(PR
  [#132](https://github.com/nowledge-co/con-terminal/pull/132) by
  [@sundy-li](https://github.com/sundy-li))_
- Kept macOS titlebar dragging from stealing tab drag/click interactions while
  preserving the normal double-click titlebar behavior. _(PR
  [#132](https://github.com/nowledge-co/con-terminal/pull/132) by
  [@sundy-li](https://github.com/sundy-li))_

## `v0.1.0-beta.60` - 2026-05-04

### Added

**Settings**

- Settings now shows when changes were last saved, keeps that timestamp when
  reopened, and offers Command-S / Control-S to save. Command-W / Control-W
  closes Settings and discards an unsaved preview when appropriate. _(PR
  [#126](https://github.com/nowledge-co/con-terminal/pull/126) by
  [@sundy-li](https://github.com/sundy-li))_

**Windows**

- Documented installation through the community-maintained Scoop bucket.
  _(PR [#123](https://github.com/nowledge-co/con-terminal/pull/123) by
  [@EFLKumo](https://github.com/EFLKumo))_

## `v0.1.0-beta.59` - 2026-05-04

### Added

**Distribution**

- Bundled `con-cli` with macOS, Windows, and Linux releases, including the
  normal installer paths and a conservative macOS repair for manual DMG and
  Sparkle installs that does not overwrite user-managed binaries. _(PR
  [#119](https://github.com/nowledge-co/con-terminal/pull/119) by
  [@wey-gu](https://github.com/wey-gu))_
- Added release checks for CLI packaging, appcasts, checksums, installer
  scripts, and isolated dev releases before promoting a beta. _(PR
  [#122](https://github.com/nowledge-co/con-terminal/pull/122) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**macOS**

- Signed the bundled `con-cli` before the main app, so notarization accepts
  the complete app bundle. _(PR
  [#121](https://github.com/nowledge-co/con-terminal/pull/121) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.58` - 2026-05-03

### Fixed

**Sessions**

- Restored each pane's saved working directory and terminal text across
  restarts, including protected folders on macOS, without inferring a path
  from the prompt. _(PR
  [#118](https://github.com/nowledge-co/con-terminal/pull/118) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.57` - 2026-05-03

### Added

**Restorable Workspaces**

- Added the first restorable-workspace implementation slice. Private session layout now round-trips every pane-local surface, including surface id, title, owner, cwd, active surface, and close-pane-when-last policy, instead of restoring only the active surface in each pane.
- Added the first private screen-text continuity slice. Con now snapshots bounded recent terminal text per pane-local surface and seeds it back through the terminal parser before the shell starts on macOS, Windows, and Linux, so restored text lives in terminal content instead of a UI overlay. This does not replay commands or export terminal text into workspace layouts.
- Added a typed, validated, layout-only `.con/workspace.toml` schema for future Con-generated export/import flows. The schema covers tabs, panes, surfaces, split geometry, cwd, and optional agent defaults, but deliberately excludes commands, conversations, history, scrollback, credentials, and trust decisions.
- Added the first layout-profile workflow. Use Command Palette or the Workspace menu to save the current window as a `.con/workspace.toml`, add a project folder/profile as tabs in the current window, or open a project folder/profile in a new window.
- Added project layout startup for explicit paths: `con <project-folder>` opens `<project-folder>/.con/workspace.toml` when it exists, while `con <workspace.toml>` opens that profile directly. Plain `con` still prefers private session restore.
- Documented the production restore model: local continuity and project-local memory come first, exported layouts are generated from user-tuned workspaces, and command/task files remain a separate future workflow.
- Documented the layout-profile "aha" flow and gesture semantics so users can distinguish automatic private restore, scratch windows, and explicit project layouts.
- Added a **Restore Terminal Text** privacy control in Settings -> General -> Continuity and a **Clear Restored Terminal History** Command Palette action that disables the feature and wipes saved restored text.

### Changed

**Startup**

- When a second Con process sees an already-live control endpoint, it now opens a fresh window session with shared history instead of cloning the last restored layout and agent conversation again. Full single-instance forwarding remains a follow-up under the app-state workspace model.
- Debug builds now use an isolated default control endpoint (`/tmp/con-debug.sock` on Unix and `\\.\pipe\con-debug` on Windows). This lets `cargo run -p con` coexist with an installed Con without suppressing the dev build's private workspace restore.

### Fixed

**Startup**

- Bounded the Unix and Windows control-endpoint probes used during second-process startup so a stale or wedged socket/pipe cannot hang Con while deciding whether to restore the saved workspace or open a fresh window.
- When `con <path>` cannot open the requested workspace profile, Con now opens a fresh shell with a visible terminal-layer error message instead of silently falling back to unrelated private restore state.
- Kept the workspace-profile error message visible even when restored terminal text continuity is disabled, without re-enabling private terminal-text restore for normal panes.

**Workspace Layout Profiles**

- Fixed cross-platform layout export so repo-relative `cwd` values are written with stable slash-separated paths on Windows, macOS, and Linux.
- Avoided capturing terminal text when exporting layout profiles, since exported profiles deliberately exclude runtime text history.
- Honored the **Restore Terminal Text** privacy setting when adding tabs from an imported layout profile, and prevented imported inactive native terminal views from staying visible behind the active tab.
- Kept terminal-text continuity default-on for existing beta users as well as new installs, while preserving the explicit Settings opt-out and **Clear Restored Terminal History** wipe action.
- Rejected edited layout profiles that define multiple panes without a layout tree, and made Con synthesize a safe split tree when exporting legacy private sessions that still have panes without layout metadata.
- Persisted shell cwd changes as soon as Ghostty reports OSC 7/PWD, so restored tabs, panes, and surfaces come back in the last reported directory instead of depending on a later unrelated save or graceful quit.
- Kept restored terminal text out of cwd decisions. Con now treats Ghostty's reported PWD as the authoritative path, avoiding stale restored prompt text overriding the live shell directory.

**Terminal, Windows and Linux Backends**

- Hardened split-pane dividers on Windows and Linux by giving the resize seam a real hit target while keeping the visible separator at one pixel. This avoids fragile overflow hit testing around terminal panes.
- Preserved restored terminal text on Linux when the IME system only prepares composition without actual marked text.

**Terminal, macOS**

- Made the embedded Ghostty initial-output restore hook fail soft for local best-effort builds while keeping macOS release packaging fail-hard, so upstream anchor drift blocks a release instead of silently shipping without terminal text seeding.
- Fixed cwd restore for macOS privacy-protected directories such as Documents and Downloads. Con's embedded Ghostty path now trusts the shell-integration cwd passed by the app instead of rejecting it during directory open/stat preflight, which macOS may deny even when the shell can `cd` there.

## `v0.1.0-beta.56` - 2026-05-03

### Changed

**Command Palette**

- Refined search, row spacing, typography, and selection styling, and rendered
  shortcuts as separate, platform-aware keycaps. _(PR
  [#112](https://github.com/nowledge-co/con-terminal/pull/112) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Terminal**

- Made Clear Terminal work from the menu and command palette on macOS,
  Windows, and Linux. _(PR
  [#112](https://github.com/nowledge-co/con-terminal/pull/112) by
  [@wey-gu](https://github.com/wey-gu))_

**Input bar**

- Kept AI command suggestions usable when a provider replies after the user
  has typed further into the same command. _(PR
  [#112](https://github.com/nowledge-co/con-terminal/pull/112) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.55` - 2026-05-02

This tag used the same source revision as beta.54.

## `v0.1.0-beta.54` - 2026-05-02

### Added

**Control Plane**

- Added human-facing rename for pane-local surfaces. Surface names can now be changed from Command Palette, the terminal context menu, the app menu, or by double-clicking a surface tab in the pane-local strip. This complements the existing `surfaces.rename` CLI/API path for orchestrators.
- Added configurable shortcuts for every human surface action: create in pane, split right/down, next/previous, rename, and close. These now show in menus, Command Palette, and Keyboard Shortcuts.
- Polished pane-local surface chrome so humans can distinguish panes from surfaces: owned or named single-surface panes now show an in-pane surface rail, surface tabs use stable `Surface N` fallback names instead of duplicate terminal cwd titles, rename edits inline in the rail, and tabs expose close plus right-click Rename/Close actions.
- Clarified the human surface model in menus and docs: surfaces are tab-like sessions inside one pane, while surface split commands create a new visible pane first. The terminal context menu now also includes Settings for direct access.
- Refined the in-pane surface rail from a full-width header into compact local chrome, so a pane with multiple surfaces no longer looks like another nested pane split.

### Fixed

**Control Plane**

- Kept inactive pane-local surfaces sized to their host pane while they are hidden. TUI coding agents launched in background surfaces now receive the same terminal rows/columns they will have when focused, avoiding incorrect layout assumptions in multi-surface orchestrator workflows. Fixes [#108](https://github.com/nowledge-co/con-terminal/issues/108).
- Fixed a crash when committing an inline surface rename from the pane-local surface rail.

## `v0.1.0-beta.53` - 2026-05-02

### Fixed

**Terminal, macOS**

- Restored terminal glass after the macOS seam-leak hardening work. Modern macOS now lets Ghostty own terminal opacity/blur again instead of drawing a second translucent AppKit backing behind the Metal surface, while legacy macOS keeps its opaque fallback.
- Restored configured UI chrome opacity for the tab bar, input bar, side bar, and agent panel. Opaque terminal-colored mattes now stay limited to seam guards; the native full-window transition underlay is disabled whenever terminal glass is active so hide/show animations no longer make the terminal temporarily opaque. Modern macOS now also uses GPUI's native blurred window backdrop when terminal blur is enabled, and terminal-adjacent bottom bar, agent panel, top tab strip, and vertical-tabs geometry snap with short reservation/release guards so native Ghostty views are not exposed before AppKit has resized them.

## `v0.1.0-beta.52` - 2026-05-02

### Added

**Control Plane**

- Added Command Palette entries for pane-local terminal surfaces. Users can now create the first surface as a visible split, create additional surfaces inside the focused pane, cycle between surfaces in that pane, and close the current surface without reaching for `con-cli`.
- Added a terminal right-click context menu across macOS, Windows, and Linux. It exposes paste/copy/clear, pane split and zoom controls, pane-local surface controls, Focus Input, and Command Palette through the same action system as keybindings and the app menu.

## `v0.1.0-beta.51` - 2026-05-01

### Fixed

**macOS**

- Window zoom and fullscreen now fill the available screen, and double-clicking
  the tab bar zooms the window again. _(PR
  [#104](https://github.com/nowledge-co/con-terminal/pull/104) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.50` - 2026-05-01

No application changes; this tag updated the previous release notes.

## `v0.1.0-beta.49` - 2026-05-01

### Fixed

**Terminal, macOS**

- Improved macOS Monterey fallback for the embedded Ghostty terminal. On macOS 12 and older, Con now explicitly keeps Ghostty's hosted IOSurface layer geometry synchronized with the native surface view, addressing reports where old macOS showed an opaque black terminal area but no visible output. Modern macOS keeps Ghostty's existing layer ownership unchanged. Tracks [#20](https://github.com/nowledge-co/con-terminal/issues/20).

## `v0.1.0-beta.48` - 2026-05-01

### Fixed

**Terminal, Linux Backend (preview)**

- Fixed Linux release artifacts so `libghostty-vt` is built for a generic Zig target instead of the CI runner's native CPU. This avoids `Illegal instruction` startup crashes on WSL and older x86_64 hosts whose CPUs do not expose the same instruction-set extensions as the release builder. Fixes [#97](https://github.com/nowledge-co/con-terminal/issues/97).

**Agent Panel**

- Fixed inline LaTeX in markdown responses so `$...$` formulas are typeset through the same cached SVG pipeline as block math instead of being shown as raw formula text. Inline formulas now inherit the surrounding text color and sit inside the prose line box for cleaner spacing. Fixes [#88](https://github.com/nowledge-co/con-terminal/issues/88).

## `v0.1.0-beta.47` - 2026-05-01

### Added

**Terminal, Windows and Linux Backends**

- Added CJK IME text input for Windows and Linux terminal panes. IME commits now enter through GPUI's platform text-input path, preedit state tracks candidate positioning at the terminal cursor, and terminal-local control / alt / special key handling remains unchanged. The macOS embedded Ghostty path is unchanged.

**Workspace**

- Added a quick vertical-tabs toggle in the top bar, Command Palette, and Keyboard Shortcuts. Defaults: Cmd+B on macOS, Ctrl+Shift+B on Windows and Linux.
- Added draggable resizing for the pinned vertical-tabs panel. The resized width is persisted in session state and restored across launches.

**Control Plane**

- Added pane-local terminal surfaces for external orchestrators. Existing `panes.*` APIs, built-in agent tools, and benchmarks keep the active-surface pane contract, while new `tree.get` and `surfaces.*` RPC/CLI commands can create, split, wait for readiness, focus, rename, drive, read, and close terminal sessions inside a pane.

### Fixed

**Terminal, macOS**

- Reduced transparent-window flashes along moving chrome seams. Agent-panel transitions, input-bar transitions, the top-bar transition, the vertical-tabs edge, the input-bar edge, and pane dividers now use tiny opaque terminal-colored seam covers on macOS instead of exposing a transparent gap or UI-colored matte.
- Restored visible macOS terminal pane dividers without reopening the transparent-window leak path. Split separators are now a subtle opaque foreground tint precomposed over the terminal background, so users can read pane boundaries while every separator pixel still stays fully opaque.
- Polished the standalone Settings window's `Save Changes` action so it reads as compact header chrome: visible enough to find, but no longer a loud primary-blue slab.
- Further hardened macOS transparent-window composition by precomposing chrome surfaces over the terminal color and letting the native Ghostty host backing slightly overdraw under GPUI seams. Fast sidebar, agent-panel, input-bar, split, and zoom motion should no longer reveal bright desktop pixels through clear backing gaps.
- Stopped continuously reflowing the macOS terminal layout during the right agent-panel hide/show animation. The panel content still animates, but the terminal/panel boundary snaps to a stable geometry so fast toggles do not expose clear backing between GPUI and the native Ghostty view.
- Added a temporary native underlay below visible macOS Ghostty surfaces during chrome transitions. It catches clear-window backing during rapid input-bar, agent-panel, tab-strip, and vertical-tabs toggles without drawing a matte over terminal text.

**Control Plane**

- Hardened pane-local surface lifecycle behavior so owned ephemeral worker panes can close when their final surface closes, inactive surfaces keep correct pane membership, replacement surfaces are materialized before focus moves to them, and `surfaces.wait_ready` only reports `ready` once the terminal is live with shell integration.

## `v0.1.0-beta.46` - 2026-04-30

### Added

**Agent Providers**

- Updated Rig to 0.36.0 and added DeepSeek V4 model support. DeepSeek now
  defaults to `deepseek-v4-flash`, keeps `deepseek-v4-pro` available in the
  model picker, and preserves the legacy `deepseek-chat` and
  `deepseek-reasoner` aliases. _(PR
  [#95](https://github.com/nowledge-co/con-terminal/pull/95) by
  [@wey-gu](https://github.com/wey-gu))_

**Panes**

- Added pane zoom for the focused split pane. Use Cmd+Shift+Enter on macOS or
  Alt+Shift+Enter on Windows and Linux to fill the terminal area, then press it
  again to restore the split layout. _(PR
  [#95](https://github.com/nowledge-co/con-terminal/pull/95) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Terminal, macOS**

- Fixed split, zoom, and unzoom operations that could leave a blank or
  transparent pane until its divider was resized. _(PR
  [#95](https://github.com/nowledge-co/con-terminal/pull/95) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.45` - 2026-04-30

### Added

**Settings**

- Opened Settings in a separate window with live appearance previews that can
  be saved or discarded. OpenAI-compatible providers can fetch model IDs from
  their configured `/models` endpoint, or accept a model ID manually when that
  endpoint is unavailable. _(PR
  [#92](https://github.com/nowledge-co/con-terminal/pull/92) by
  [@wey-gu](https://github.com/wey-gu))_

**Keyboard**

- Added Cmd/Ctrl+1–9 to select tabs and macOS Cmd+Backtick to cycle windows.
  The pane picker keeps its own bare 1–9, A, and F shortcuts. _(PR
  [#92](https://github.com/nowledge-co/con-terminal/pull/92) by
  [@wey-gu](https://github.com/wey-gu))_

### Fixed

**Terminal**

- Reduced RGB color fringing around Windows terminal glyphs by using grayscale
  DirectWrite antialiasing. _(PR
  [#91](https://github.com/nowledge-co/con-terminal/pull/91) by
  [@wey-gu](https://github.com/wey-gu))_
- Made fast macOS trackpad scrolling use Ghostty's precise-scroll path and
  avoided unnecessary scroll-container sync for hidden tabs. _(PR
  [#93](https://github.com/nowledge-co/con-terminal/pull/93) by
  [@wey-gu](https://github.com/wey-gu))_

**Workspace**

- Kept the bottom input bar within the terminal column, clear of the tab
  sidebar and agent panel. _(PR
  [#93](https://github.com/nowledge-co/con-terminal/pull/93) by
  [@wey-gu](https://github.com/wey-gu))_

## `v0.1.0-beta.44` - 2026-04-29

### Added

**Terminal**

- Added terminal file-drop and file-path clipboard paste. Dropped files now paste quoted paths into the active terminal pane instead of being ignored.
- Added image clipboard forwarding for TUI agents such as Codex. When the clipboard contains image bytes, Con forwards a native Ctrl+V keypress so the TUI can attach the image through its own OS-clipboard workflow.
- Added conservative file-URI clipboard parsing so Linux file-manager copies exposed as `text/uri-list` paste as quoted file paths instead of raw `file://` text.
- Hardened terminal Copy/Paste action handling on Windows and Linux so menu/command-dispatched paste uses the same path as the terminal keyboard shortcut.

## `v0.1.0-beta.43` - 2026-04-28

### Added

**Terminal**

- Added terminal URL opening by modifier-clicking visible links: Cmd-click on macOS, Ctrl-click on Windows and Linux. macOS uses libghostty's native link action, while Windows and Linux use a bounded visible-row detector with pointer-cursor feedback so ordinary terminal rendering remains off the hot path.

### Fixed

**Agent Panel**

- Fixed generic Markdown code fences that contain shell prompts, including compact prompt forms like `$amp --version`, so they infer bash highlighting instead of rendering as unhighlighted `code` blocks.

**Terminal**

- Fixed terminal font selection accepting GPUI-only pseudo font families such as `.ZedMono`, which could make macOS Ghostty text render with uneven spacing or overlapping glyphs. Existing bad configs now fall back to the default terminal font, and the Terminal Font picker hides those pseudo families.

## `v0.1.0-beta.42` - 2026-04-27

### Fixed

**Terminal, Windows Backend (preview)**

- Fixed Windows terminal scroll direction so wheel and touchpad gestures follow the platform scroll intent instead of feeling reversed against classic scrolling setups.
- Fixed Tab and Shift+Tab in the Windows terminal so shells and TUIs receive completion/navigation keys instead of GPUI focus navigation swallowing them.
- Fixed Windows terminal scrollbar rendering to cache libghostty-vt scrollbar state by terminal generation instead of polling the expensive scrollbar query during every paint.
- Fixed Windows terminal scrollbar dragging so stale drag state is cleared if the mouse is released outside the terminal pane.

**Terminal, Linux Backend (preview)**

- Fixed Tab and Shift+Tab in the Linux terminal preview with the same terminal-local key capture used on macOS and Windows, preventing GPUI focus navigation from swallowing shell completion keys.

## `v0.1.0-beta.41` - 2026-04-27

### Fixed

**Terminal, Windows Backend (preview)**

- Fixed custom terminal fonts on Windows resolving through the wrong DirectWrite collection, which could make glyphs appear incomplete or spaced apart when a system font such as JetBrains Maple Mono was selected.
- Fixed Windows fallback rendering for CJK and missing default fonts by reserving Unicode-derived two-cell atlas slots for wide glyphs and falling back to installed monospace system fonts before proportional UI fonts.
- Fixed new Windows terminals starting in con's install directory. New panes now honor a valid explicit cwd and otherwise start from the user's home directory instead of inheriting the launcher directory.
- Fixed Windows terminal scrollback controls by adding a visible draggable scrollbar and wiring wheel gestures to libghostty-vt's viewport scrollback path when the shell has not requested mouse tracking.

------

## `v0.1.0-beta.40` - 2026-04-27

### Added

**Agent Panel**
- Added first-class rich Markdown blocks for Mermaid diagrams and LaTeX-style math. Mermaid code fences and display math now render off the UI thread into cached GPUI images with source fallbacks, while inline math uses dedicated math typography instead of being flattened into generic code.
- Mermaid diagrams now render with light/dark-aware colors so diagrams remain readable in both light and dark themes.

**Keyboard**
- Changed the input focus shortcut into a true Input / Terminal toggle. On macOS, Cmd+I now switches from the terminal to the input surface, then back to the first terminal pane when pressed from the input bar or agent-panel input.

### Fixed

**Agent Panel**
- Fixed Mermaid and display math inside nested Markdown containers such as blockquotes and lists so they use the same cached rich renderer as top-level blocks instead of falling back to source text.
- Fixed inline math detection so hyphenated prose and dollar ranges such as `$end-to-end$` or `$3-5$` are not misread as math.
- Fixed inline math rendering for identifier-style formulas such as `$theta$` and `$velocity$`.
- Fixed dark-theme Mermaid diagrams with custom light node fills so missing Mermaid `color:` styles are inferred from fill luminance instead of leaving white text on light shapes.
- Fixed display math SVGs in dark mode so formulas use theme-aware foreground colors and re-render correctly after theme switches.
- Fixed rich Mermaid and math render caching during streaming so replacing a parsed Markdown document with equivalent block content no longer discards already-rendered SVG images.
- Fixed repeated rich-render source-string allocation during ordinary repaint, reducing avoidable memory churn when scrolling chats with diagrams or formulas.
- Fixed display-math fallback styling so it uses the neutral block math style instead of inline-math chips inside an already styled block.
- Consolidated blockquote and list layout rendering for cached rich blocks and fallback Markdown blocks so future spacing and typography changes cannot drift between the two paths.

**Terminal**
- Fixed macOS IME English-mode commits in the terminal so direct ASCII input keeps the normal shell key path and does not disable shell ghost suggestions, while marked CJK composition still uses the IME text path. Buffered ASCII commits are now replayed as per-character key events instead of one synthetic multi-character key.

**Keyboard**
- Fixed the Input / Terminal toggle fallback so Cmd+I never focuses a hidden input surface. If neither the agent-panel input nor the bottom input bar is visible, Cmd+I now reveals and focuses the bottom input bar.

## `v0.1.0-beta.39` - 2026-04-26

### Added

**Workspace — Vertical Tabs**
- Added a vertical-tabs layout for the workspace tab strip. Toggle in *Settings → Appearance → Tabs → Vertical Tabs*.
- Two runtime states:
  - **Collapsed (rail)** — narrow icon rail (~44 px). Smart icon per tab. Hovering an icon pops a small **floating tab card** anchored to the cursor (name, optional subtitle, pane count, SSH / unread badges). The card is informational only — it never displaces the rail or the terminal pane and dismisses the moment the cursor leaves the icon. Drag an icon directly to reorder.
  - **Pinned panel** — full panel (~240 px) with two-line rows (name in system font, optional cwd / `user@host` subtitle in mono). Persisted across restart via `session.vertical_tabs_pinned`.
- Smart per-tab naming. Priority: **user override → AI summary → SSH host → focused process** (parsed from the OSC-set terminal title — `vim README.md`, `htop`, `less log.txt`, etc.) **→ cwd basename → shell**. Bare shells fall through so a row never reads as "bash" when there's something more useful.
- AI labels and icons via a new `TabSummaryEngine` in `con-core`. Each tab's `(cwd, recent commands, OSC title, recent terminal scrollback)` is summarized by the user's already-configured suggestion model into a 1–3 word label and one icon from a closed Phosphor set: `terminal`, `code`, `pulse`, `book-open`, `file-code`, `globe`.
- The AI summarizer uses a JSON response shape (`{"label": "...", "icon": "..."}`) with a tolerant bracket-balanced parser instead of the original `LABEL|ICON` plain-text format, so reasoning models and Markdown-fenced answers are handled without rendering malformed labels.
- Periodic AI re-summarization now polls `request_tab_summaries` every 3 s. The engine stays gated on `agent.suggestion_model.enabled`, short-circuits SSH tabs to host + globe with no LLM call, and uses a per-tab context cache plus 5 s success budget so re-asks stay bounded.
- Smart per-tab icons keyed off the focused process when no AI is available: `terminal` for shells, `globe` for SSH, `</>` for editors (vim/nvim/nano/emacs/helix/code), `pulse` for monitors (htop/top/btop/k9s), `book-open` for pagers (less/more/man/bat), `file-code` for git tools (git/lazygit/tig/gh). User-labelled tabs still get a smart icon picked from the live process / SSH signal — or from the AI summary when available.
- No emoji anywhere in the panel — every glyph is a Phosphor SVG.
- Long paths collapse to `…/parent/last`; `$HOME` collapses to `~`.
- Inline rename: double-click a row's label, or right-click → Rename. Enter commits, Esc cancels. The label is persisted via a new `user_label` field on `TabState`. Reset Name in the context menu clears the override and falls back to smart auto-naming.
- Right-click context menu per row: Rename / Duplicate / Reset Name (if user-labelled) / Move Up / Move Down / Close Tab / Close Other Tabs.
- Drag-to-reorder works in both rail and pinned modes. The dragged tab follows the cursor as a small floating chip; a 2-px primary-color line marks the drop target between rows in pinned mode; the rail uses a hover-bg pill to signal the drop target. Drop fires `SidebarReorder`, which the workspace applies in-place and persists.
- Visual hierarchy follows the design language: a single selection signal (elevated white pill — no accent bar duplication), action affordances (rename pencil, close X) hover-only on every row including the active one, surface separation via opacity blending (no borders, no shadows), system font for labels (terminal-chrome consistency reserved for the row icon and subtitle).
- Width tweens 220 ms ease-out cubic between rail and pinned; floating card appears instantly (Apple tooltip pattern, no transition).
- Pinned/collapsed state and the orientation choice persist across restarts (`vertical_tabs_pinned` in session, `appearance.tabs_orientation` in config). Horizontal tabs remain the default for backward compatibility with every shipped beta. Switching orientation at runtime takes effect immediately.

### Improved

**Agent Panel**
- Reworked long restored agent replies to cache rendered Markdown by block, so typing, scrolling, and revealing more content no longer recreate every paragraph/table/code layout inside a large assistant response.
- Fixed wide Markdown table scrolling so vertical transcript scroll no longer gets hijacked into sideways table movement, while preserving a structured rich-table layout with a native horizontal scrollbar for oversized tables.
- Added more deliberate transcript gutters so user and assistant messages no longer collide with the panel edge or scrollbar.
- Normalized con's embedded mono font family for GPUI-rendered code blocks and terminal chrome so Markdown code uses the intended IoskeleyMono face instead of platform font fallback.
- Hardened restored-session Markdown caching so stale assistant views are cleared when switching or clearing conversations, and in-flight Markdown parses cannot attach to the wrong message after reruns or state swaps.

**Terminal — Windows Backend (preview)**
- Made Windows command rendering feel substantially closer to native terminals by closing the full PTY-to-paint loop: ConPTY output wakes are preserved, stale readbacks are discarded with mailbox semantics, row-local D3D readbacks stay row-local through GPUI image handoff, and delayed command-start output remains latency-critical long enough to present fresh frames.
- Aligned the default Windows shell choice with Windows Terminal when possible by reading its configured default profile before falling back to `pwsh.exe`, `powershell.exe`, `%COMSPEC%`, and `cmd.exe`; `CON_SHELL` remains the explicit override.
- Added `CON_LOG_FILE` so Windows terminal profiling can write con's own logs directly to a file without PowerShell `*>` redirection, avoiding redirected standard handles that can steal shell output away from the ConPTY pane.
- Fixed Windows ConPTY child process creation so shells do not inherit con's redirected stdout/stderr handles during profiling, which could send the PowerShell banner/prompt into `con-profile.log` instead of the terminal pane.
- Reduced redundant Windows pre-echo repaint work by letting handled keyboard input wait for actual VT/ConPTY progress instead of forcing a speculative GPUI repaint on every key press.
- Reduced Windows output batching by preserving successive ConPTY wake signals instead of draining them into a single repaint request before GPUI has had a chance to present intermediate progress.
- Reduced Windows slideshow-style command redraws by treating the staging ring as a true mailbox during PTY-driven output: once a fresher VT snapshot is submitted, older completed readbacks are no longer presented ahead of it.
- Tightened Windows staging mailbox behavior further so command bursts discard older in-flight readback cache entries and present the newest completed frame instead of replaying intermediate full-screen snapshots.
- Extended Windows interactive low-latency mode long enough to cover delayed command-start output, so shells and TUIs that begin painting a few hundred milliseconds after Enter can still take the freshest-frame path instead of falling back to delayed non-blocking readback.
- Reduced Windows input/readback latency by deriving exact changed VT rows even when libghostty-vt reports a full render-state dirty flag, then copying only those pixel rows from the D3D render target into the staging readback texture for small terminal updates.
- Reduced Windows readback cost with dirty-row D3D copies while preserving translucent-terminal correctness by replacing dirty rows in a CPU backing frame instead of alpha-blending row overlays over stale pixels.
- Expanded Windows profiling behind `CON_GHOSTTY_PROFILE` so one run now captures ConPTY read-chunk cadence, renderer sub-stage timings (drain/draw/submit/block-drain), `RenderSession::render_frame`, and the GPUI image-wrap stage alongside the shared VT snapshot timings; idle unchanged frames are filtered by default, with `CON_GHOSTTY_PROFILE_VERBOSE=1` available for every-frame traces.

## `v0.1.0-beta.38` - 2026-04-24

### Fixed

**Interface**
- Completed pane-close keyboard handling instead of only showing dead UI. `Close Pane` is now a real configurable shortcut in Settings, with app-level defaults that do not collide with terminal EOF (`Cmd+Opt+W` on macOS, `Alt+Shift+W` on Windows/Linux). Windows/Linux pane split defaults now use `Alt+D` / `Alt+Shift+D` instead of fragile symbol-based bindings.
- `Close Pane` now escalates cleanly when nothing smaller remains to close: last pane closes the tab, and the last tab quits the app.
- Fixed the last-pane quit path so quitting through `Close Pane` or terminal-exit escalation uses the same session save and surface teardown path as the normal app quit action.
- Fixed the command palette scroll behavior on all platforms. Mouse-wheel scrolling and scrollbar dragging no longer snap back to the selected row on every repaint.
- Reduced agent-panel stalls on session-open, long live responses, and oversized reply expansion by making message markdown and persisted reasoning parse lazily, rendering in-flight replies as cheap plain-text previews, parsing full reply markdown off the UI thread when opened, and caching expensive inline markdown text-run transforms so repeated rich-render passes do less work.
- Reduced severe hangs when expanding long real-world agent replies in markdown. Inline code inside long prose/table cells now renders through single `StyledText` runs instead of exploding into large flex-wrapped chip trees.
- Reduced another major markdown-render cost for long agent replies. Assistant message bodies now live behind their own markdown-document entities, and fenced code blocks render as one highlighted text layout per block instead of one GPUI row per line.
- Reduced agent-panel rerender churn further by isolating whole assistant rows behind their own entities. Old restored sessions and live token streaming no longer force the parent panel loop to rebuild every assistant message row on each update.
- Moved the main agent transcript off a single flex-column scroll surface and onto GPUI's variable-height `ListState` path, so old long sessions no longer require the whole conversation tree to be measured and repainted as one document during scroll.
- Reduced restored-session interaction lag by stopping ordinary composer keystrokes from notifying the whole agent panel, keeping long restored markdown from hydrating in the background, and rendering agent-panel inputs with the terminal mono font.

**Terminal — Windows Backend (preview)**
- Reduced the first-frame flash when splitting a new pane on Windows. Brand-new panes now paint their configured terminal background while the first renderer image is still warming up, instead of briefly showing a transparent hole.

## `v0.1.0-beta.37` - 2026-04-24

### Improved

**Terminal — Linux Backend (preview)**
- Reduced Linux preview renderer CPU cost by caching per-row `StyledText` text/runs in `linux_view` and only rebuilding rows marked dirty by the VT snapshot, plus cursor-affected rows.
- Reduced Linux command-to-paint latency by waking the terminal view directly from PTY output instead of waiting for the workspace idle poll loop to discover new output.
- Added shared VT snapshot timing instrumentation behind `CON_GHOSTTY_PROFILE` so large command-start redraw costs on Windows/Linux can be measured directly.
- Documented the remaining Linux performance constraint explicitly: after the row-cache and direct-wake changes, the longer-term fix remains the planned glyph-atlas grid renderer and a lighter-weight shared VT snapshot contract.

### Fixed

**Release pipeline — multi-platform race**
- Fixed `irm https://nowled.ge/con-ps1 | iex` (and the `install.sh` equivalents) failing with `✗ no ZIP found for windows-x86_64` when the Linux release job won the create-and-upload race ahead of the Windows / macOS jobs. Each `release-{linux,macos,windows}.yml` now creates the GitHub release as `--draft`, so `/releases/latest` and the public REST API stay blind to the tag while assets are uploading. A new `release-finalize.yml` workflow watches all three platform workflows via `workflow_run` and atomically promotes the draft to public only once every platform reports a `success` conclusion for the same `head_sha`. If a platform fails, the draft stays drafted on purpose — better to block than to ship an incomplete release.

## `v0.1.0-beta.36` - 2026-04-24

### Fixed

- Windows con no longer be laggy!!!

## `v0.1.0-beta.35` - 2026-04-23

### Fixed

- Fixed Linux con cannot support older GLIBC

## `v0.1.0-beta.34` - 2026-04-23

### Added

**Terminal — Linux Backend (preview)**
- Added the first real Linux terminal pane: Unix PTY, shared `libghostty-vt` parser, GPUI styled-cell paint path, and the same app shell/control socket as macOS and Windows.
- Added Linux styled-cell rendering for SGR colors, bold, italic, underline, strikethrough, inverse, and block cursor state.
- Added Linux theme propagation from app settings into the VT parser at spawn time and during live theme changes.
- Added Linux client-side decorations, transparent rounded windows, and KWin Wayland backdrop blur where the compositor exposes it.

**Release and Packaging**
- Linux now has the same one-liner installer + auto-update story as macOS / Windows. The single `install.sh` (`curl -fsSL https://con-releases.nowledge.co/install.sh | sh`) detects the host OS and routes Darwin to the existing DMG flow or Linux to a new tarball flow that drops `con` into `~/.local/bin`, registers a `.desktop` launcher entry, and installs the 256x256 hicolor icon.
- A new `scripts/linux/release.sh` builds the artifact (`cargo build --release` with `CON_RELEASE_VERSION` / `CON_RELEASE_CHANNEL` baked in via `option_env!`, `--strip-debug`, stage + tar.gz + sha256), and a new `.github/workflows/release-linux.yml` mirrors the Windows release workflow: builds on `ubuntu-latest`, publishes the tarball to the same GitHub release the macOS / Windows jobs share, and updates the Sparkle-shaped appcast at `https://con-releases.nowledge.co/appcast/{channel}-linux-x86_64.xml` so the in-app notify-only updater can discover new builds.
- Added a notify-only Linux updater that polls the same Sparkle-shaped appcast XML the Windows backend uses, surfaces "Update now" in Settings → Updates, and re-runs `install.sh` with `CON_INSTALL_VERSION` pinned to the appcast's chosen version so beta-channel users do not silently get downgraded to stable when GitHub's `/releases/latest` skips prereleases. Sparkle itself stays macOS-only — Linux follows the Windows model (notify-only checker against the shared XML schema, then re-runs `install.sh` to apply).
- All three release workflows (`release-macos.yml`, `release-windows.yml`, `release-linux.yml`) now mark `v*-dev.*` tags as `--prerelease` when calling `gh release create`. Dev tags are internal smoke tests and must not appear in `/releases/latest`. Beta tags stay as regular releases for now because con is still in an all-betas era — the latest beta is what every fresh install should download. When stable v0.1.0 ships, `*-beta.*` will move under the same `--prerelease` rule so beta and stable channels stop colliding on `/releases/latest`.

### Improved

**Terminal — Linux Backend (preview)**
- Resolved IoskeleyMono font-family lookup on Linux so the embedded mono font is used instead of a proportional fallback.
- Reduced Linux terminal latency by replacing a full snapshot equality check with a generation-counter comparison and tightening the idle poll loop.

**Terminal — Windows Backend (preview)**
- Reduced Windows renderer hot-path work by skipping redundant default-background blank-cell instances, avoiding full-frame zero-fill before D3D readback, and only sorting the instance stream when a frame contains overflowing wide glyphs.
- Reduced Windows interactive terminal latency by marking user-driven updates latency-critical so the freshest submitted frame wins over stale readback, while keeping resize/fullscreen frames on the non-blocking staging path.

### Fixed

**Terminal — Linux Backend (preview)**
- Stopped the Linux "Waiting for shell prompt..." placeholder from flashing when long-lived shells enter alt-screen TUIs.

**Terminal — Windows Backend (preview)**
- Fixed Windows settings, theme, session, history, OAuth, conversation, and global skills paths so they no longer use `con` as a filesystem segment, avoiding Win32 reserved-device-name failures such as `os error 267`.
- Fixed Windows `con-ghostty` builds that failed in Ghostty/uucode with `uucode_build_tables.exe: FileNotFound` by defaulting Zig's global cache to a short path when `ZIG_GLOBAL_CACHE_DIR` is unset.
- Hardened Windows Zig cache selection so `con-ghostty` only auto-selects a short cache path when the chosen directory is actually writable, falling back cleanly instead of failing later inside Zig.
- Fixed Windows fullscreen/maximize redraws in alt-screen apps such as Neovim by forcing a full VT snapshot after resize/full invalidation instead of trusting per-row dirty flags for newly exposed rows.
- Fixed a Windows maximize/fullscreen hang where the first interactive redraw after a large resize could block the UI thread trying to rescue stale readback slots; the staging ring now uses mailbox semantics, stays non-blocking under true backlog, and still allows low-latency interactive presents when a clean slot is available.
- Fixed Windows resize/render-state drift by snapshotting Ghostty's actual render-state rows/cols during asynchronous resize catch-up and by including snapshot geometry in the renderer invalidation key so the corrected frame is not skipped as "unchanged".
- Fixed Windows VT resize to report Ghostty the renderer's real cell metrics instead of re-deriving per-cell pixels from pane size and grid count.
- Fixed a Windows input-latency hole where the low-latency hint could be consumed before ConPTY echo/prompt output advanced the VT; input-driven fast presents now stay armed until the next VT generation arrives.
- Fixed a Windows typing-latency cadence issue where sustained local input could fall back to stale-frame presents mid-burst; interactive low-latency mode now stays armed across a short typing/paste burst instead of only a single echoed generation.
- Fixed Windows terminal-pane bounds capture to measure a dedicated full-size wrapper during prepaint, avoiding zoom/maximize cases where sizing from image/layout children could stop the image quad short and hide the bottom command row.
- Reduced Windows steady-state input latency by moving terminal image generation out of the prepaint callback and into the main render path, removing an extra frame where freshly rendered images previously only became visible on the following paint.
- Reduced a Windows staging-ring latency edge where mailbox submission could miss an already-clean slot and unnecessarily disqualify the freshest-frame path during interactive typing.

**Interface**
- Fixed the macOS 12 fallback layering path. Monterey keeps an opaque top-level window to prevent desktop bleed-through, but the GPUI root above the embedded Ghostty `NSView` stays transparent so the terminal surface is not painted over by the fallback background.

### Documentation

- Updated the Linux implementation notes, tracker mirror, and postmortem for the first real Linux terminal preview.
- Updated build-system and Windows-port notes to document the shared `con-paths` crate and the current Windows renderer performance track.

## `v0.1.0-beta.33` - 2026-04-22

### Improved

**Terminal — Windows Backend (preview)**
- Tuned low-hanging renderer performance issues in the Windows D3D11/DirectWrite path.
- Wired terminal theme colors, opacity, and transparency into the Windows renderer.
- Hardened Windows resize/readback behavior, theme switching clear colors, and DWM backdrop behavior across the beta feedback loop.

## `v0.1.0-beta.32` - 2026-04-21

### Added

**Release and Packaging**
- Added Windows in-place auto-update flow and appcast support.

### Fixed

**Release and Packaging**
- Preserved the full beta tag in Windows release/appcast version metadata so beta update comparisons do not collapse to `0.1.0`.
- Made the PowerShell installer ASCII-safe for `irm | iex` usage.
- Updated release/download documentation for the renamed `con-terminal` repository.

## `v0.1.0-beta.31` - 2026-04-21

### Added

**Interface**
- Added a titlebar gear button on Windows and Linux for opening Settings.

**Release and Packaging**
- Added Windows PowerShell installer and release palette entries.

### Fixed

**Terminal — Windows Backend (preview)**
- Switched Windows builds to the console subsystem behavior needed for terminal process startup.
- Baked the full release channel/version into the Windows binary for update polling and user-visible version display.

## `v0.1.0-beta.30` - 2026-04-21

### Added

**Terminal — Windows Backend (preview)**
- Shipped the runtime-validated Phase 3b Windows glyph-atlas renderer: ConPTY plus `libghostty-vt`, D3D11/DirectWrite rendering, HLSL shaders, glyph atlas packing, Nerd Font/PUA handling, wide-glyph ordering, and cursor z-order handling.
- Promoted Windows from planned work to the first beta surface in the docs.

### Fixed

**Release and Packaging**
- Hardened the Windows release workflow against Defender interference, Zig/uucode spawn flakes, Windows runner instability, and MAX_PATH-sensitive cache paths.
- Renamed in-tree repository URLs from `nowledge-co/con` to `nowledge-co/con-terminal`.

## `v0.1.0-beta.29` - 2026-04-21

Tag-only release workflow iteration folded into the `v0.1.0-beta.30` GitHub release notes.

### Changed
- Renamed repository URLs to `nowledge-co/con-terminal`.

## `v0.1.0-beta.28` - 2026-04-21

Tag-only release workflow iteration folded into the `v0.1.0-beta.30` GitHub release notes.

### Fixed
- Pinned the Windows release runner to `windows-2022` and added on-failure diagnostics.

## `v0.1.0-beta.27` - 2026-04-21

Tag-only release workflow iteration folded into the `v0.1.0-beta.30` GitHub release notes.

### Fixed
- Retried Windows release builds around intermittent Zig/uucode spawn failures.

## `v0.1.0-beta.26` - 2026-04-21

Tag-only release workflow iteration folded into the `v0.1.0-beta.30` GitHub release notes.

### Fixed
- Disabled Defender real-time scanning during Windows release builds.

## `v0.1.0-beta.25` - 2026-04-21

Tag-only release workflow iteration folded into the `v0.1.0-beta.30` GitHub release notes.

### Added
- Advanced the Windows beta port toward the first published Windows preview.

## `v0.1.0-beta.24` - 2026-04-20

### Improved
- Shipped CI fixes, documentation updates, and broad UI/terminal polish before the Windows beta push.

## `v0.1.0-beta.23` - 2026-04-20

### Added
- Landed Windows support phase 0: non-macOS build scaffolding, portability gates, and an initial Windows-renderable terminal path.

## `v0.1.0-beta.22` - 2026-04-16

### Improved
- Shipped a broad optimization pass across terminal/app behavior.

## `v0.1.0-beta.21` - 2026-04-16

### Added
- Added Kimi provider support for coding workflows.

### Fixed
- Fixed Homebrew promotion and release workflow YAML issues.

## `v0.1.0-beta.20` - 2026-04-15

### Added
- Added Homebrew cask and a one-line install path.

### Improved
- Shipped another beta optimization pass and Zig CI hardening.

## `v0.1.0-beta.19` - 2026-04-15

### Fixed
- Polished terminal cursor behavior for CJK IME input.

## `v0.1.0-beta.18` - 2026-04-15

### Added
- Added early installer work and beta feature polish.

### Fixed
- Fixed Vim quit handling, IME text input issues, macOS hotkeys, terminal flashing, and Ghostty Zig CI pinning.

## `v0.1.0-beta.14` - 2026-04-14

### Improved
- Optimized settings, markdown table rendering, and CJK rendering paths.

## `v0.1.0-beta.3` - 2026-04-14

### Added
- Added configurable UI font size.

### Fixed
- Fixed a markdown code-block rendering performance issue.

## `v0.1.0-beta.1` - 2026-04-14

### Added
- Initial public beta of con.
- Added the first release workflow, app bundle/release infrastructure, documentation, and upstream dependency cleanup.

### Fixed
- Fixed early Sparkle startup/release-upload issues and ordered-list wrapping alignment.
