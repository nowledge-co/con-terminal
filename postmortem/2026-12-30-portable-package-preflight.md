# A signed package could pass preflight and fail at installation

During the Stable rehearsal, two signed fixtures passed the draft audit.
One Windows ZIP contained a second con-cli.exe in a subdirectory. A Linux
archive included a symlink. Neither fixture was published.

The audit looked up files by their expected paths. The portable updater
checks every member and extracts only unique executable and identity names.
It would reject both packages before replacing anything.

Preflight now walks the portable archives, checking member types, paths,
counts, sizes and duplicate target names before reading the identity.
Both fixtures fail the audit. The official beta.254 Windows and Linux x86_64
archives pass these member checks. The local finalizer rehearsal still accepts
the valid five-platform matrix and rejects a changed disk image.

Keep this check aligned with con-update when changing the archive layout.
A passing package audit does not establish successful launch on each platform.
