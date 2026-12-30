# Reporting a security concern

If a terminal program can run commands without approval, a revoked phone can
still connect, or an update exposes private data, please contact Nowledge Labs
privately at [hello@nowledge-labs.ai](mailto:hello@nowledge-labs.ai?subject=con%20security).
Use **con security** in the subject so the team can route your report.
Start with a short description of the impact, the affected builds and the
steps needed to reproduce it with disposable data. Ask for a private transfer
method before sharing any sensitive files.

Please keep security details out of public issues and pull requests.
If you accidentally shared a secret, revoke or rotate it at its source.
Deleting the post alone cannot invalidate it.

## What has access

- **Local automation.** A process that can use the [control socket](docs/con-cli.md)
  can read terminal output and send input with your shell's permissions.
  Keep the socket local. An owner label helps scope cleanup but grants no
  separate operating system identity.
- **Phones and tablets.** [Mobile Access](docs/mobile-access.md) starts off by
  default. A viewer can read terminal contents. A controller can also type.
  For a lost phone, choose **Mobile Devices → Revoke access** on the desktop.
  **Stop Mobile Access** revokes all devices. Quitting con or forgetting the
  desktop on a phone leaves desktop approvals intact. Stop an independently
  configured tunnel separately.
- **Agent requests.** The [built-in agent](docs/agent.md) can include terminal
  context in requests to your selected provider. Set `con.agent.auto_context = false`
  to omit automatic context from new requests. Your message and prior
  conversation still go to that provider. Programs running in a terminal,
  including other agents, have their own settings.
- **Tool access.** Review the workspace path and command before approving
  access. Local file reads, listings and searches can expose project contents
  to the built-in agent even if they leave every file unchanged. Keep
  automatic tool approval off for unfamiliar workspaces.
- **Session recovery.** On macOS, [native resume](docs/native-agent-sessions.md)
  can reopen a linked conversation on startup using the installed agent and
  your current credentials. To restore the layout without restarting those
  agents, set `con.appearance.resume_agent_sessions = false`. This leaves the
  agent's own history intact.
- **Agent Handoff.** Check the preview before passing work to another agent.
  It can contain commands, file paths and excerpts from a conversation.
  Filtering recognizes some common credential formats. Review the remaining
  text for sensitive information before sharing it with another provider.
- **Updates.** Include the release channel and installation method in update
  reports. [Direct installs and package managers](docs/install.md#updates)
  can have different update paths.

## Reporting an ordinary bug

[Open an issue](https://github.com/nowledge-co/con-terminal/issues/new) with
the con version, OS, architecture, expected result and shortest steps that
reproduce the problem. For mobile issues, include both the desktop and phone
builds, whether the phone used the app or browser, and whether the failure
followed sleep, a network change or an update.

Use invented hostnames and sample commands. Crop screenshots and review
each log line before sharing. Leave out pairing QR codes and links, cookies,
tokens, command history, session files, private paths and raw transcripts.
If you suspect a permissions failure, use the private contact above.
