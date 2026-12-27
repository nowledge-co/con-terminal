# Nested pane dividers lagged behind the pointer

A divider inside a second horizontal split moved roughly half the pointer
distance. Both the starting offset and total drag extent were based on
window chrome estimates on Windows and Linux. Even with exact root bounds,
using the whole root width for an inner split understated its ratio change.

Use the measured pane viewport for both ends of the drag. Follow the
divider's ancestors along its axis, subtracting the divider and applying
the corresponding child ratio at each parallel split. Perpendicular splits
leave that axis unchanged. Keep the existing minimum-size clamp.

The regression test moves a nested divider by 45 logical pixels and checks
the resulting leaf boundary. Verify pointer displacement, not just whether
the split ratio changed.
