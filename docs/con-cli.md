# con-cli and surfaces

`con-cli` is the command-line handle for a running con app. It is installed with
con on macOS, Windows, and Linux.

Most users do not need it. Use it when another program, script, test runner, or
agent needs to inspect the visible terminal, create panes, drive pane-local
surfaces, or ask con's built-in agent.

External agents should get a real terminal to work with, not a headless shell
that behaves differently from what the user sees.

## Check that con is reachable

Start con first, then run:

```sh
con-cli identify
con-cli tabs list
con-cli panes list
```

For scripts and agent adapters, prefer JSON:

```sh
con-cli --json identify
con-cli --json tree
```

`con-cli` asks the running app for state instead of guessing from outside the
terminal.

Closing a tab, pane or terminal in con asks for confirmation when an agent is
still open, including idle agent TUIs and active built-in requests. Bulk tab
closes use one confirmation for the whole selection. **Keep Open**, Escape or
Enter at the initial dialog focus leaves the sessions running.

`tabs close` and `surfaces close` return an error without closing anything when
the target has an open agent, or a close confirmation is already open. Use con's
visible close action to confirm; a saved native conversation reference alone
does not count as a running agent.
While confirmation is open, structural tab/terminal changes and focus changes
also return an error; state queries and native session reports remain available.

## Agent skill

The repository includes a vendor-neutral [con skill](https://github.com/nowledge-co/con-terminal/tree/main/skills/con-terminal)
for agents that can run `con-cli`. It covers visible shell work, pane-local
workers, parallel worktrees, and supported Agent Handoff flows.

Install it into your coding agent with:

```sh
npx skills add nowledge-co/con-terminal --skill con-terminal
```

Choose the coding agents to install to, or add `-a codex` / `-a claude-code`.
Add `-g` for user-wide installation. con and `con-cli` must already be installed.

## Agent workflows

Use the skill when you want your coding agent to coordinate work in con:

```text
Use con to review this change in a separate worker session. Keep the current
terminal untouched, write a report, and verify the findings before summarizing.
```

```text
Use con to split this task between implementation and tests. Give parallel
writers separate worktrees, keep workers in one pane as surface tabs, and
review their diffs before integrating anything.
```

```text
Continue this Codex task in another installed agent using Agent Handoff.
Review the transferred context and coordinate the source before editing.
```

Choose the smallest arrangement that fits the work. Run a single shell check
with `panes exec`; create a worker split when side-by-side visibility matters;
add surfaces inside that pane for more sessions. Extra surfaces keep running
when hidden. Separate worktrees prevent file collisions, while separate ports,
sockets, and test databases prevent runtime collisions.

Give each worker a specific goal, file ownership, acceptance checks, and a
unique result/report path. Save the returned tab, pane, and surface identities.
Only control task-owned sessions or ones the user explicitly names. A surface's
`owner` label helps bookkeeping but is not an access-control lock.

Observe → submit once → wait for evidence → verify → integrate. A successful
input write is not proof that the agent accepted the task. A fresh program
report is not proof that the code works. Review the report, inspect the diff,
and run relevant checks. Preserve the normal permission flow and leave results
open when the user may want to inspect them.

### Observe a worker's reported state

```sh
con-cli --json panes status --tab 1 --pane-id 0
con-cli --json surfaces status --tab 1 --surface-id 7
```

Check `con-cli --json capabilities` for `surfaces.status` and
`surfaces.wait_status`; older app/CLI builds need an update to use these commands.
Both read the same explicit OSC 7501 facts. The pane form addresses its active
surface; the surface form keeps targeting that exact session even when hidden.
`tree` and `surfaces list` also include `program_status` for each surface.

For a reporting worker, capture the cursor **before** sending its next prompt
(this example uses `jq`):

```sh
baseline=$(con-cli --json surfaces status --tab 1 --surface-id 7 |
  jq -er '.program_status.cursor')
con-cli --json surfaces send-text --tab 1 --surface-id 7 -- \
  'Read /absolute/path/task.md and write the requested report.'
con-cli --json surfaces send-key --tab 1 --surface-id 7 enter
con-cli --json surfaces wait-status --tab 1 --surface-id 7 \
  --after "$baseline" --timeout 30
```

Read the result's `status` and `record`, not just its exit code. Defaults match a
fresh root `done`, `blocked`, or `error`; `--record-id build/test` selects an
exact child record, and repeated `--state` options customize the states. A
`blocked` report needs inspection, not automatic approval. Timeouts are valid
observations and do not submit or cancel anything.

Terminal initialization (`wait-ready`), readiness for agent input, reported
state, and verified task completion are separate checkpoints. A program that
never reports OSC 7501 remains unknown; use explicit result artifacts and
bounded observation rather than guessing from a quiet screen. See
[program-status semantics](program-status.md#observe-reports-from-an-agent).

## SSH terminfo cache

Con also provides the cache command used by shell integration. It is a local
metadata cache: entries identify a host where Con's `xterm-ghostty` terminfo
has already been installed. It does not store credentials, SSH keys, command
output, or remote data.

```sh
con-cli +ssh-cache --host=example.com
con-cli +ssh-cache --add=example.com
con-cli +ssh-cache
con-cli +ssh-cache --remove=example.com
con-cli +ssh-cache --clear
```

The host check exits `0` when an entry is present and `1` when it is absent,
so shell integration can use it without parsing output. Cache entries are
stored under Con's platform-specific user cache directory and are written
atomically. `--expire-days N` filters entries older than `N` days for list and
host checks. On macOS, the installed app bundle exposes this command through
the compatibility entry point expected by Ghostty's shell integration, so SSH
terminfo setup works without a separate Ghostty executable.

## Pane commands

Read terminal content:

```sh
con-cli --json panes read --tab 1 --pane-id 0 --lines 120
```

Create a visible split:

```sh
con-cli --json panes create --tab 1 --location right --command "htop"
```

Creation returns immediately with `pane_id`, the initial `surface_id`,
`terminal_state`, and a `wait_ready` command. A `starting` terminal may
have `is_alive: false` while the PTY is being initialized. Keep the returned
IDs and wait on that surface before retrying. Reuse your original `--socket`
option if you specified one.

```sh
con-cli --json surfaces wait-ready --tab 1 --surface-id <id> --pty-only --timeout 30
```

Add `--title` to name the first terminal in the pane. The JSON field
`focus_changed` reports whether creation moved focus to the new terminal
or selected the new tab, as measured when creation happens.

```sh
con-cli --json panes create --tab 1 --background --title "Live log" --wait --timeout 15
```

`panes create`, `surfaces create`, and `surfaces split` accept `--wait` to
return after a live PTY is observed. The default wait is 30 seconds, and
`--timeout` accepts 1–300 seconds. Check `status` for `ready`, `timeout`,
or `exited`. A timeout is a successful creation result and retains the IDs.
Use those IDs to wait again. A live PTY still does not establish that an
interactive program has reached its input prompt.

Use `--pty-only` for a live PTY without requiring shell integration. Inspect
the returned `status`; a timeout does not close the surface. For an interactive
TUI, follow this with a bounded check for the program's actual input prompt
using `surfaces read`. For a confirmed line-oriented prompt, send one line
and Enter in a single write to an explicit target.

```sh
con-cli --json surfaces send-text --tab 1 --surface-id 7 --submit -- 'Review the test results'
```

`--submit` requires a nonblank line without control characters. Put literal
arguments after `--`. Check the target first because tab numbers can change.
This resolves the destination once and appends the same LF as `send-key enter`.
For TUIs that treat rapid input as a paste, use plain `send-text`, inspect
the draft, then issue `send-key enter` separately if needed. Never retry a
submission blindly.

If the program emits OSC 7501, take a
baseline before submission and use `surfaces wait-status`. Otherwise use a
program-defined completion marker or result artifact. A quiet screen alone
does not establish that a turn finished.

Run a command visibly in a shell pane:

```sh
con-cli --json panes exec --tab 1 --pane-id 0 -- cargo test -q
```

`create --command` takes one shell string. `panes exec` takes a program and
separate arguments. For shell syntax in `exec`, pass the shell explicitly,
for example `-- sh -c 'cargo test && cargo check'` on Unix.
The CLI exits zero only when the terminal reports that the command succeeded.
With `--json`, stdout still contains the result, including the command’s exact
`exit_code` or `null` if the terminal did not report one.
Use `con-cli --version` to report the companion build when filing an issue.

Run `con-cli asset-notices` to read the bundled OpenMono, Ioskeley Mono,
Phosphor, LobeHub, Magpie, Ghostty and GPUI notices offline. On macOS the
command also includes Sparkle. `con-cli --json asset-notices`
returns an object keyed by asset name. These notices travel with the CLI
even when an installer copies only the two executables. They cover the named
assets and runtimes. The Rust dependencies entry lists selected license
texts and versioned source links. The [inventory](https://github.com/nowledge-co/con-terminal/blob/main/scripts/release/dependency_inventory.py)
also includes development and build dependencies.

Use `pane_id` for follow-up automation. Pane indexes can change when a user
splits, closes, or rearranges panes.

## Background workers

Use `tabs new --background` to add a tab without selecting it. For a worker
in an existing tab, `surfaces create --background` adds a stacked surface
and either `panes create --background` or `surfaces split --background` adds
a pane. These options preserve the current selection and keyboard focus.
A hidden terminal may remain in `starting` until its first presentation
layout. If readiness times out, retain the returned IDs to retry the wait.

Set a distinct `--owner` label with `panes create`, `surfaces create`, or
`surfaces split`. Use the returned surface ID with `--owner` to check the
label before closing a worker:

```sh
con-cli surfaces close --tab 1 --surface-id 7 --owner my-task --close-empty-owned-pane
```

The label is a target check. Closing a running agent still requires confirmation
in con. `--close-empty-owned-pane` permits removal of an eligible ephemeral pane
when its last surface is closed. After the agent exits normally, you can
use owner-checked cleanup for its remaining shell.

An explicit tab name takes precedence. If the tab has no explicit name,
the focused surface’s `--title` takes precedence over the title reported
by the running program.

## Surface commands

A pane is a visible split region. A surface is a terminal session inside one
pane. Every pane has one active surface, and a pane can host more surfaces when
you want pane-local tabs.

This is the pattern most subagent tools want:

1. Create the first worker as a visible split.
2. Add later workers as surfaces inside that worker pane.
3. Drive each worker by `surface_id`.
4. Close each worker surface when it finishes.

Create the first worker pane:

```sh
con-cli --json surfaces split \
  --tab 1 \
  --pane-id 0 \
  --location right \
  --title worker-1 \
  --owner pi-interactive-subagents \
  --command "codex"
```

Create another worker inside the same pane:

```sh
con-cli --json surfaces create \
  --tab 1 \
  --pane-id <worker_pane_id> \
  --title worker-2 \
  --owner pi-interactive-subagents \
  --command "codex"
```

Wait before sending input:

```sh
con-cli --json surfaces wait-ready --surface-id <surface_id> --timeout 10
```

Drive the worker:

```sh
con-cli --json surfaces send-text --surface-id <surface_id> "explain this repo"
con-cli --json surfaces send-key --surface-id <surface_id> enter
con-cli --json surfaces read --surface-id <surface_id> --lines 120
```

Close it:

```sh
con-cli --json surfaces close --surface-id <surface_id>
```

If a worker pane was created only for owned surfaces, an orchestrator can ask con
to close that pane when its last surface closes:

```sh
con-cli --json surfaces close \
  --surface-id <surface_id> \
  --close-empty-owned-pane
```

## Ask the built-in agent from a script

`agent ask` uses the same in-app agent session you see in the side panel:

```sh
con-cli --json agent ask --tab 1 "Summarize what is happening in this tab"
```

That means the response appears in con, uses the tab's current context, and
follows the same provider and approval settings as the UI.

## Automation rules

- Use `--json` for anything a program will parse.
- Use `pane_id` and `surface_id` after discovery.
- Call `surfaces wait-ready` before driving a new surface.
- Treat `panes exec` as visible shell control, not a hidden subprocess runner.
- Give orchestrator-created surfaces an `--owner` so cleanup can be scoped.
- Re-read `tree` after user-visible layout changes.

The socket is local to the user session. It is not a remote API, and it does not
change shell permissions. If a script can drive `con-cli`, it can drive the
visible terminal you already opened.

### Compatibility for worker scripts

For a named worker, combine the creation options in one call. This works
with `panes create`, `surfaces create`, and `surfaces split`.

```sh
con-cli --json panes create --tab 1 --background --title "Live log" --owner build-log --wait --timeout 15
```

Use `pane_id` and `surface_id` to address the worker in that tab. Branch on
`status` before sending input. `focus_changed` describes the creation event
only. During the wait the user can move focus or close the worker. If a
required field is absent or the status is unfamiliar, inspect `tree` before
continuing. Never substitute the focused terminal for a missing target.

Keep integrations on the documented commands and JSON fields. Additional
fields can appear in any release. Private helper commands beginning with
`+`, display labels and the socket implementation can change independently.
When upgrading, check the changelog for incompatible changes and migration
instructions before enabling writes.

When changing channels, check both `con-cli --version`
and the [shared settings](settings.md#upgrading-or-switching-channels).
Application state files, including saved sessions and history, are internal.
Use the CLI for automation instead of editing those files.

### Handling results in scripts

Check the process status **and** the JSON result. Ignore additional fields.
Treat diagnostics on stderr as human-readable text. Use the CLI bundled with
the running desktop and check `con-cli --json capabilities` before relying on
optional operations.

| Outcome | What to do |
| --- | --- |
| Creation with `--wait` returns `status: timeout` | Keep the returned IDs. Wait on the same surface instead of creating a duplicate. |
| `panes exec` exits nonzero with JSON | Read `exit_code` for the shell result. A null value means completion is unknown. The CLI process status does not encode the shell code. |
| Owner check or live-agent close refused | Recheck the target in `tree`. Use the desktop to confirm closing a running agent. |
| Lost connection, invalid reply or mismatched request ID | The action may already have happened. Inspect the workspace or command result before repeating a write. |

Tab positions can change. Resolve pane and surface IDs within the chosen tab
again after a move between layouts or windows, or after restarting con.
An owner label helps avoid closing the wrong worker. It grants no additional
authority. Third-party TUIs without a completion signal need an application-specific
check before an automation can safely submit the next turn.

## Socket path

Beta and Stable share the same default control address. Replacing the
`con-cli` link changes the executable, but commands still reach the process
listening there. Before sending input, use `con-cli --json identify` and
`con-cli --json tree` to confirm the target. Stop if the workspace is unclear.
Debug builds have a separate default address.

For an independent instance, set `CON_SOCKET_PATH` at launch and use the same
address with `--socket`. This selects the control endpoint only. A second
process sharing a session file can still open a temporary workspace.

On macOS or Linux, use a directory private to your account.

```sh
# In one terminal
CON_SOCKET_PATH="$HOME/.con-alt.sock" con

# In another terminal
con-cli --socket "$HOME/.con-alt.sock" --json identify
```


## Resume after app or machine restart

On macOS with the default zsh integration, start `claude`, `codex` or `agy`
normally. Check for **Native conversation linked** before quitting. Starting
a CLI alone may leave nothing to resume.

con resumes linked conversations by default. To keep the layout and resume
manually, turn off **Settings → General → Session Recovery → Resume Agent Sessions**.
An explicit opt-out survives upgrades. See [native agent sessions](native-agent-sessions.md)
for supported agents, privacy boundaries and the `surfaces resume-agent` and
`surfaces forget-agent` commands.
