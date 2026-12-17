# Terminal notifications lost their source

A click could activate con without navigating to the terminal that requested
attention. The macOS bridge submitted title and body without a source or
response delegate. Linux did not register a portal action and Windows had no
toast click handler.

Bind notifications to a terminal incarnation. On the UI thread, look up its
current workspace and surface, including inactive tabs and hidden stack members.
Select a background surface before revealing the tab so delayed keyboard focus
targets the right terminal. An old bootstrap task may only reassert focus for
the still-selected terminal. A closed terminal cannot activate its replacement.
A modal retains keyboard focus.

Exercise the same notification after reordering tabs, moving panes to another
window, zooming a sibling, closing the source, and opening a confirmation.
Distinguish native notification response tests from a real system banner click.

GPUI has a single macOS response delegate. Component initialization replaces
earlier registrations, and its own registry ignores outside notifications.
Install a forwarding delegate after component initialization. Preserve GPUI's
foreground presentation and unrelated responses. Testing a delegate in isolation
does not detect registration order errors.
