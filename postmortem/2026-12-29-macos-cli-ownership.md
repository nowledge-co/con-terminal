# macOS CLI ownership across channels

During the 1.0 migration review we found that starting a second installed
channel could redirect the shell CLI to that app. The direct installer also
forced its link over existing files. The startup helper removed the original
link before creating its replacement.

The installer now preserves occupied paths and opens the installed bundle by
path. Startup repairs a stale managed link through a same-directory rename
only after the previous bundle disappears. If staging fails, the old link
remains. An installed bundle missing its helper is treated as still present.

Test both installation and launch. Neither should change an existing channel
selection as a side effect. An explicit switch still needs a separate handoff
that verifies the destination and shell resolution.
