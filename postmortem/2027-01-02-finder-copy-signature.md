# Finder copies invalidated the macOS resource seal

The public arm64 1.0.2 DMG, mounted app and ditto copy all passed signature
and notarization checks. Finder copying from the same image to an isolated
Applications folder on APFS on macOS 27.2.1 produced a rejected app.
Thirteen Ghostty theme filenames changed to decomposed Unicode. Normalizing
paths made the trees match. The separate missing ZIP ticket did not cause it.

Normalize resource entries before signing. Check the spellings on the mounted
DMG and in the extracted ZIP, and keep the accented theme regression in CI.
Preserve the logical names so users can still select their existing themes.
Test a Finder copy as well as the command-line installer when investigating
first-launch failures. Do not remove quarantine or change Gatekeeper settings.
