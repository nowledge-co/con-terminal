# New windows could start in the focused project

A new window opened from a terminal could start in the previous project's
directory. Directory-sensitive shell hooks could then load project variables
again. The window action did not copy an interactive shell's exported variables.

The workspace intercepted NewWindow ahead of the application handler and passed
the focused terminal's cwd as an explicit launch directory. The app already
had a fresh-session path for the same action. Which path ran depended on focus.

Let the app handle NewWindow everywhere. A fresh session carries history and
chrome preferences but leaves the starting directory to normal shell and terminal
configuration. New tabs still follow the focused directory. Explicit folder
launches and restored sessions retain their own directories.

Check both the tab and its initial pane for stale paths, and exercise New Tab
and New Window from the same project. Testing only the fresh-session constructor
would miss a future action handler that injects an explicit path again.
