# Terminal workflows

con should disappear until you need it. With one tab open and the panels hidden,
the app is a clean terminal surface. The extra controls are there for the
moments when they save movement: running a command across panes, asking the
agent, opening a split, or focusing a worker.

## Choose a shell on Windows and Linux

Press **Ctrl+Shift+P** and search for a shell, distribution or **Profiles**.
Pick **New Tab**, **Split Right** or **Split Down** to use it once. For example,
you can run PowerShell next to Ubuntu without changing your default.

To make the choice stick, open **Settings → General → Terminal** and choose
**Default Profile**. **Automatic** keeps your existing shell preference.
Restart con after installing a shell or registering a new WSL distribution.

## Restore Ctrl shortcuts after a terminal app exits

Some terminal apps ask for extended keyboard reporting so they can distinguish
more shortcuts. If Ctrl+A starts printing something like `^[[97;5u` after
an app exits, compare it with a fresh pane in the same shell.

If a single app enabled this mode and exited without restoring it, run
`printf '\033[<u'` at the affected POSIX shell prompt to pop one keyboard
mode. Test Ctrl+A again. Avoid adding this to shell startup or repeatedly
popping modes. An outer application such as tmux may still need its own mode.

If this persists, note the OS, con version, application and whether it happens
outside SSH or tmux when reporting [#226](https://github.com/nowledge-co/con-terminal/issues/226).

## Trackpad zoom on macOS

Spread two fingers over a terminal to enlarge its text. Pinch to reduce it. Each terminal keeps its own text size. Two-finger scrolling still scrolls the terminal, including inside full-screen terminal applications.

## Keep terminal notifications visible on macOS

Open **Settings → General → Notifications** in con. If prompted by the card,
choose **Allow Notifications**. Select **System Settings**, enable **Desktop**
and choose **Persistent**. If macOS opens the notifications list, select the
copy of con you use. Return to con to see the updated style.

Persistent alerts stay until dismissed. Click an alert to return to the
terminal that sent it. Choose **Temporary** to have macOS hide alerts
automatically. macOS controls the timeout.

## The workspace model

con uses a few names consistently:

<p align="center">
  <img width="1080" alt="Con workspace with terminal panes, tabs, and the agent panel" src="https://github.com/user-attachments/assets/81dcf6e4-6074-497e-98b8-00c884442cc2" />
</p>

| Name | Meaning | Use it for |
| --- | --- | --- |
| Window | A top-level app window | Separate projects or monitors |
| Tab | A workspace inside a window | One project, task, or long-running shell set |
| Pane | A visible split region inside a tab | Side-by-side shells, servers, logs, editors |
| Surface | A terminal session inside one pane | Multiple agent or worker sessions without adding more visible splits |

Most terminal work only needs tabs and panes. Surfaces are advanced; they are
there when one visible pane should host several terminal sessions.

## Focus without reaching for the mouse

| Action | macOS | Windows / Linux |
| --- | --- | --- |
| Switch focus between terminal and input | <kbd>⌘</kbd> <kbd>I</kbd> | <kbd>⌃</kbd> <kbd>⇧</kbd> <kbd>I</kbd> |
| Show or hide the input bar | <kbd>⌃</kbd> <kbd>`</kbd> | <kbd>⌃</kbd> <kbd>`</kbd> |
| Show or hide the agent panel | <kbd>⌘</kbd> <kbd>L</kbd> | <kbd>⌃</kbd> <kbd>⇧</kbd> <kbd>L</kbd> |
| Show or hide vertical tabs | <kbd>⌘</kbd> <kbd>B</kbd> | <kbd>⌃</kbd> <kbd>⇧</kbd> <kbd>B</kbd> |
| Open Command Palette | <kbd>⌘</kbd> <kbd>⇧</kbd> <kbd>P</kbd> | <kbd>⌃</kbd> <kbd>⇧</kbd> <kbd>P</kbd> |

When in doubt, open Command Palette and search by the action name.

On macOS, [Quick Terminal](quick-terminal.md) can give you a separate
drop-down terminal from anywhere on the system. It is optional and off by
default.

## Tabs and windows

Use a new tab when the work belongs to the same window. Use a new window when
you want a separate space, usually for another project or display. New windows
use the normal starting directory. New tabs follow the focused terminal’s
directory when available. Opening a specific folder still starts there.

| Action | macOS | Windows / Linux |
| --- | --- | --- |
| New window | <kbd>⌘</kbd> <kbd>N</kbd> | <kbd>⌃</kbd> <kbd>⇧</kbd> <kbd>N</kbd> |
| New tab | <kbd>⌘</kbd> <kbd>T</kbd> | <kbd>⌃</kbd> <kbd>⇧</kbd> <kbd>T</kbd> |
| Next tab | <kbd>⌃</kbd> <kbd>Tab</kbd> | <kbd>⌃</kbd> <kbd>Tab</kbd> |
| Previous tab | <kbd>⌃</kbd> <kbd>⇧</kbd> <kbd>Tab</kbd> | <kbd>⌃</kbd> <kbd>⇧</kbd> <kbd>Tab</kbd> |
| Select tab 1-9 | <kbd>⌘</kbd> <kbd>1</kbd> ... <kbd>9</kbd> | <kbd>⌃</kbd> <kbd>1</kbd> ... <kbd>9</kbd> |

Vertical tabs are useful once tab titles matter more than tab position. Rename a
tab when its purpose is stable.

On macOS, drop a folder onto con's Dock icon to open a new window with a
shell in that folder. From a script or another terminal, use
`open -a "con Beta" "/path/to/project"` (use the installed app's name).
This also works while con is already running.

Drag a tab into another tab's terminal area to turn it into panes. The preview
shows the incoming half; a multi-pane tab keeps its own layout and terminal
stacks. Hover another tab briefly during the drag to reveal its layout first.
Drag a tab or pane to **New window**, shown during dragging, to give it a separate
window without restarting its terminals. Escape cancels the move. Window-local
mouse capture may also allow releasing outside the source window.

A running built-in con request must finish before its tab moves to a new window.
Native Codex/Claude Code sessions can move while running. Tabs containing con
conversation history move intact to new windows, but cannot be merged into
another tab's panes because panes do not have separate con conversation panels.

## Panes

Panes are visible splits. They are the right tool when you need to see more than
one terminal at once.

| Action | macOS | Windows / Linux |
| --- | --- | --- |
| Split right | <kbd>⌘</kbd> <kbd>D</kbd> | <kbd>Alt</kbd> <kbd>D</kbd> |
| Split down | <kbd>⌘</kbd> <kbd>⇧</kbd> <kbd>D</kbd> | <kbd>Alt</kbd> <kbd>⇧</kbd> <kbd>D</kbd> |
| Toggle pane zoom | <kbd>⌘</kbd> <kbd>⇧</kbd> <kbd>Enter</kbd> | <kbd>Alt</kbd> <kbd>⇧</kbd> <kbd>Enter</kbd> |
| Close pane | <kbd>⌘</kbd> <kbd>⌥</kbd> <kbd>W</kbd> | <kbd>Alt</kbd> <kbd>⇧</kbd> <kbd>W</kbd> |

Pane zoom is for short bursts of focus. It does not stop sibling panes; it only
gives the active pane the full terminal area.

When a tab has more than one pane, each pane shows a compact title bar. Use it
to see which pane is focused, close a pane, or fullscreen that pane without
leaving the split layout. Drag the title bar to rearrange panes, or drag it into
the tab strip to move that pane into its own tab. When surfaces fill its header,
drag a surface label to move the complete pane and its stack.

If you want the cleanest possible terminal surface, hide pane title bars from
Settings -> Appearance. The shortcuts and terminal context menu still expose the
same pane actions.

## Browse files

The file browser includes dotfiles and dot-directories such as `.gitignore`
and `.venv`. Directory contents load when expanded; structural changes refresh
the tree while preserving expanded directories and the active file.

Select a file in the file browser or search results to preview it in an editor
pane. The italic file tab is temporary: selecting another file replaces it
without adding more tabs.

Double-click the file tab to keep it open. Editing or saving the file also keeps
it, so browsing cannot replace your changes. Selecting a file that is already
open returns to its existing tab.

Use the file row's **Open in editor tab** button when you want a permanent tab
right away. This does not replace the temporary tab. Images use the same
temporary-tab behavior, but remain read-only.

When editing an HTML file (`.html` or `.htm`), choose **Open in browser** in
its tab bar to view the saved file in your default browser. Save your edits
first if you want to see them; this action does not save the editor buffer.

## The input bar

The input bar is one surface with three modes:

- **Smart** decides whether your text is a shell command or an agent request.
- **Command** sends text to the terminal.
- **Agent** sends text to the built-in agent.

This keeps con from becoming a chat app wrapped around a shell. You can hide the
bar when you want a plain terminal, bring it back when you need a command or
question, and switch modes without changing context.

## Broadcast commands

Command mode can target more than one pane. Use the pane picker to send a
command to the focused pane, every pane, or a selected set. The picker mirrors
the current pane layout, so you can choose by position instead of remembering
pane numbers.

<p align="center">
  <img width="1080" alt="Con pane broadcast picker mirroring the current split-pane layout" src="https://github.com/user-attachments/assets/21e295c9-34eb-465c-90b8-5ba3163182e5" />
</p>

## Advanced: surfaces

A surface is a terminal session inside one pane. Think of it as a pane-local
tab.

Use surfaces when you want several live terminal sessions but do not want to
keep splitting the screen smaller. This is especially useful for coding agents,
subagents, or task-specific shells that should share one visible worker area.

| Action | macOS | Windows / Linux |
| --- | --- | --- |
| New surface in focused pane | <kbd>⌘</kbd> <kbd>⌥</kbd> <kbd>T</kbd> | <kbd>Alt</kbd> <kbd>⇧</kbd> <kbd>T</kbd> |
| New surface pane right | <kbd>⌘</kbd> <kbd>⌥</kbd> <kbd>D</kbd> | <kbd>Alt</kbd> <kbd>⇧</kbd> <kbd>→</kbd> |
| New surface pane down | <kbd>⌘</kbd> <kbd>⌥</kbd> <kbd>⇧</kbd> <kbd>D</kbd> | <kbd>Alt</kbd> <kbd>⇧</kbd> <kbd>↓</kbd> |
| Next surface | <kbd>⌘</kbd> <kbd>⌃</kbd> <kbd>]</kbd> | <kbd>Alt</kbd> <kbd>⇧</kbd> <kbd>]</kbd> |
| Previous surface | <kbd>⌘</kbd> <kbd>⌃</kbd> <kbd>[</kbd> | <kbd>Alt</kbd> <kbd>⇧</kbd> <kbd>[</kbd> |
| Rename surface | <kbd>⌘</kbd> <kbd>⌥</kbd> <kbd>R</kbd> | <kbd>Alt</kbd> <kbd>⇧</kbd> <kbd>R</kbd> |
| Close surface | <kbd>⌘</kbd> <kbd>⌥</kbd> <kbd>⇧</kbd> <kbd>W</kbd> | <kbd>Alt</kbd> <kbd>⇧</kbd> <kbd>X</kbd> |

Only panes with multiple surfaces, owned orchestrator sessions, or explicit
surface names show the in-pane surface strip. Ordinary panes stay clean.

## Terminal menu

Right-click the terminal for common actions:

- copy and paste
- clear terminal
- split or close panes
- zoom the pane
- create, rename, switch, or close surfaces
- focus the input bar
- open Settings or Command Palette

The menu uses the same actions as shortcuts and Command Palette. If an action
has a shortcut, the menu shows it.

## Links, paste, and files

Use the platform modifier to open links from terminal output:

- macOS: hold <kbd>⌘</kbd>, then click a URL.
- Windows and Linux: hold <kbd>⌃</kbd>, then click a URL.

In a mouse-aware TUI, an ordinary click still belongs to the app. Hold the
modifier to open a terminal link instead.

On macOS, hover a terminal link and press <kbd>⌘</kbd><kbd>C</kbd> to copy its
complete address, even if it wraps across several lines. A text selection
takes priority over the hovered link.

Paste text normally. Dragging files into the terminal sends their paths. When a
TUI supports image/file paste protocols, con forwards compatible clipboard and
drop payloads through the terminal path.

## Project layouts

If a project has a workspace shape worth keeping, save it as a layout profile.
Profiles are project files for recreating tabs, panes, surfaces, names, and
working directories. See [Workspace profiles](workspace-layout-profiles-guide.md).

If the behavior inside that layout becomes repeatable, turn it into a
[skill](skills-and-workflows.md).
