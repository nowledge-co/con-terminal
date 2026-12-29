# Session ownership across launches

Use **New Window** inside the running app for work that should reopen together.
Those windows share a save worker. Open windows contribute their tabs to one
layout. When the last window closes, its layout is retained.

A separate process using the same session path opens a **Temporary** window.
Click the warning in the title bar for details. Narrow windows show just
the warning icon. **History paused** means that the layout can still be
saved, but con cannot write the separate command history file.

A temporary window starts fresh.
It can read saved history and window preferences. It does not automatically
resume the owner's tabs, replace the layout or history, or remove private
program resume records. Save any work in that process before quitting.
Closing the original process does not promote a stale window. Quit the extra
instance and launch again to resume normal saving.

## How it works

- The first process to lock the layout tries to claim history next. An isolated
  layout can still save when another app owns the shared history file. For
  independent fixtures, set both `CON_SESSION_PATH` and `CON_HISTORY_PATH`
  as well as a separate control socket.
- Each lease uses an open file beside the state file, for example
  `session.json.writer.lock`. Its presence is normal even after a crash.
  **Do not remove it.** The operating system releases the lock on process
  exit. Atomic replacement of the JSON file leaves the lock intact.
- Look for `Not saving` in the app log. If the warning persists after closing
  all instances, check the directory permissions and lock file type.
- Windows and Linux portable updates use one recovery snapshot in the app data
  directory. Only the default layout owner can stage or consume it. Close
  other instances before installing an update.

Beta and Stable cooperate when both builds implement this protocol and share
state paths. Older releases and external editors can still write the files.
This mechanism does not merge histories, coordinate configuration edits or
change shell history and agent profiles.

## Checking a packaged portable upgrade

Use an isolated Windows or Linux installation and a disposable profile. Open
two windows in the same app instance. Give each a distinct tab and native
conversation, then stack a shell over each agent and leave the shell selected.
Record the mapping locally, including surface order and the latest history entry.

Install a signed update through Settings. After relaunch, expect both tabs in
one window. Check that each shell is still selected and each hidden agent links
to its original conversation, even when the windows reused local pane IDs.
Check that the latest history entry survives and the pending update snapshot
has been consumed. Report the platform, builds and outcomes without posting
session identifiers, paths or transcript contents.
