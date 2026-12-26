# Mobile displayed a restore command as a directory

A restored Claude Code task showed the correct name above a shell title
containing the con executable path. The mobile workspace only carried titles,
so the header joined ancestor labels in the position users read as a path.
An automatic tab title can also belong to a different pane.

The desktop now publishes the working directory alongside each visible
terminal and uses only explicit tab labels for grouping. Mobile builds its
captions from the selected surface and omits unavailable directory metadata.
The path is display metadata, never an input to command execution.

Keep display names separate from location. Check a renamed task across pane
switches, long paths, missing metadata and surface-scoped grants.
