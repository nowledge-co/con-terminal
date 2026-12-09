# Mobile terminal touch intent

The first TUI scroll implementation assumed two fingers would arrive together,
remain almost exactly the same distance apart and have a midpoint inside the
terminal grid. A gesture that the browser took over or that failed any of those
conditions could be lost. Separately, a touch-generated click anywhere on live
output opened the keyboard while it was closed.

Vertical drag now starts with either one or two contacts. The second contact
rebases the gesture, natural finger spread is tolerated and wheel coordinates
are bounded to the visible terminal cells. Touch-action reserves vertical
motion on scrollable surfaces. The click path opens input only at the live
cursor row or via the explicit keyboard control.

Shell history uses the mirrored Ghostty viewport. Its thumb reports a real
history position, supports dragging and keyboard navigation, and hides after
use. TUI wheel reports do not have a remote application scrollback position.

Validate with sequential contact and movement, not only a synthetic event with
two perfectly parallel contacts. Include ordinary output taps, a direct input
tap and mouse-wheel input when reviewing the mobile viewport.
