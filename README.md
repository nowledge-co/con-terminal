<p align="center">
  <a href="https://con.nowledge.co/"><img src="assets/app-icons/con-raccoon-tail-A6.png" width="88" alt=""></a>
</p>
<h1 align="center">con</h1>
<p align="center"><strong>A fast terminal with an optional agent.</strong><br>
Keep your shell, SSH and tmux workflows.<br>Ask for help with what’s on screen.</p>

<p align="center">
  <a href="https://con.nowledge.co/news/1-0/">Introducing con 1.0</a> &nbsp; · &nbsp;
  <a href="#install">Install</a> &nbsp; · &nbsp;
  <a href="https://con.nowledge.co/docs/quick-controls/">32s demo</a> &nbsp; · &nbsp;
  <a href="https://con.nowledge.co/#terminal">Try it live</a> &nbsp; · &nbsp;
  <a href="https://con.nowledge.co/docs/">Docs</a>
</p>

<video controls muted playsinline preload="metadata" width="100%" aria-label="con quick controls demo" src="https://github.com/user-attachments/assets/2b6f6145-e400-4a74-a951-cd8221493a17"></video>

<p align="center">
  <a href="https://github.com/user-attachments/assets/2b6f6145-e400-4a74-a951-cd8221493a17">Direct video</a> &nbsp; · &nbsp;
  <a href="docs/screenshots.md">Screenshots</a> &nbsp; · &nbsp;
  <a href="#connect-a-phone-or-tablet">Mobile</a>
</p>

## Install

Each desktop installer includes the terminal and its companion CLI, `con-cli`.
[Download the latest Stable release](https://github.com/nowledge-co/con-terminal/releases/latest)
or use a command below. To move from Beta, open **Settings → General → Updates**
and turn off **Beta updates**. On older builds, choose **Preview Stable**.
[Package managers handle channel changes separately](docs/install.md#updates).

**macOS** · Homebrew

```sh
brew install --cask nowledge-co/tap/con
```

**Linux (preview) and macOS** · Shell installer

```sh
curl -fsSL https://con-releases.nowledge.co/install.sh | sh
```

**Windows** (preview) · PowerShell

```powershell
irm https://con-releases.nowledge.co/install.ps1 | iex
```

On [Mandara](https://mandara.sh/), install con from **Studio → Applications → Mandara apps**.

For Flatpak, AUR, Scoop and updates, see the [installation guide](docs/install.md).
Track platform support for [Windows](https://github.com/nowledge-co/con-terminal/issues/34)
and [Linux](https://github.com/nowledge-co/con-terminal/issues/18).

## Quick controls

When a build fails, open the agent panel and ask what went wrong. The
[built-in agent](docs/agent.md) can read the current pane, propose a fix and
run commands where you can see them. Choose a provider in [Settings](docs/settings.md).

| Action | macOS | Windows / Linux |
| --- | --- | --- |
| Toggle the agent panel | ⌘ L | Ctrl Shift L |
| Move between the terminal and input bar | ⌘ I | Ctrl Shift I |
| Toggle the input bar | ⌃ &#96; | Ctrl &#96; |
| Cycle Smart, Command and Agent modes | ⌘ ; | Ctrl ; |
| Toggle vertical tabs | ⌘ B | Ctrl Shift B |

In Command mode, use the pane picker to send one command to several shells.
See [all shortcuts](docs/quick-controls.md#shortcuts) and the optional
[Quick Terminal for macOS](docs/quick-terminal.md).

## Connect a phone or tablet

[![Desktop con running Codex and Claude Code side by side, with the same Codex session open on a phone](docs/images/mobile-access-agents.webp)](docs/mobile-access.md)

Follow a long-running task from your phone. With control enabled, you can
reply to a prompt, attach an image or open another pane.

1. Keep your computer awake with con running. Choose the phone icon in the title bar and [set up a Cloudflare Tunnel](docs/mobile-access.md#set-up-with-your-agent).
2. Scan the pairing code with your phone’s camera to open the browser, or scan inside the companion app.
3. Compare the six digits on both screens and approve the device on your computer. For read-only access, choose **Switch to view only** before scanning.

[Android 9+ APK](https://con.nowledge.co/download/android) ·
[iPhone and iPad via TestFlight](https://testflight.apple.com/join/am1WZ2dx) ·
[Pairing and mobile controls](docs/mobile-access.md)

## Work with coding agents

Run Claude Code in one pane and Codex in another. Keep a test runner in a
third, or stack several terminal sessions (called **surfaces**) in one pane.
On macOS with zsh, con can [resume linked conversations](docs/native-agent-sessions.md)
after a restart. Recovery is on by default. On macOS, Agent Handoff can also pass context
to another supported agent in the same worktree.

To let a coding agent coordinate work across terminals, install the optional
[con-terminal skill](skills/con-terminal/SKILL.md) after installing con.

```sh
npx skills add nowledge-co/con-terminal --skill con-terminal
```

Try asking your agent to run tests in a new pane, keep your current pane
focused and report the first failure. To inspect the workspace yourself,
run `con-cli --json tree` while con is open.

For parallel changes, give each writer a separate worktree. Use
[surface IDs](docs/con-cli.md#agent-workflows) to address individual sessions
and [program status reports](docs/program-status.md#observe-reports-from-an-agent)
to follow their progress. Verify the output before treating a quiet terminal
as finished.

## Learn more

- [Platform support and known limitations](docs/install.md#platform-support) and [mobile troubleshooting](docs/mobile-access.md#connection-or-input-problems)
- [Terminal workflows](docs/terminal-workflows.md) and [saved workspace layouts](docs/workspace-layout-profiles-guide.md)
- [Configuration](docs/impl/configuration.md) and [custom slash commands](docs/skills-and-workflows.md)
- [Build from source](HACKING.md), [architecture](DESIGN.md) and [documentation for agents](https://con.nowledge.co/llms.txt)
- [Report a bug or security concern](SECURITY.md) and [review access to terminal data](SECURITY.md#what-has-access)
- [Changelog](CHANGELOG.md) and [MIT license](LICENSE)

## Credits

con builds on [Ghostty](https://github.com/ghostty-org/ghostty),
[GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui),
[gpui-component](https://github.com/longbridge/gpui-component) and
[Rig](https://github.com/0xPlaygrounds/rig). Its visual design draws on
[Phosphor Icons](https://phosphoricons.com/), [Flexoki](https://stephango.com/flexoki),
[Iosevka](https://typeof.net/Iosevka/) and [Ioskeley Mono](https://github.com/jewlexx/ioskeley).
[Warp](https://www.warp.dev/) inspired the original project.
