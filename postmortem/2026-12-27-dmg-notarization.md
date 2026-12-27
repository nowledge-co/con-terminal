# DMG notarization failed after the app was accepted

Both beta.243 application archives passed Apple notarization. Both disk
images returned Invalid for the main executable signature. The workflow
continued to stapling because notarytool exited successfully, obscuring
the rejection behind a missing-ticket error. The Apple logs identify
the affected file but do not establish which step caused the rejection.

Stage the app with ditto, mount the signed image read-only, compare the
executable to the source and verify the mounted bundle before submission.
Require Accepted in the structured result and print the issue list when
Apple rejects a submission. Keep Gatekeeper and ticket validation in place.

## Confirmed cause in beta.244

The mounted image check showed pairs of missing and added Ghostty themes.
HFS+ decomposed accented characters in filenames after codesign sealed
the resources. A signed fixture with Wixárika failed on HFS+ and passed
on APFS. Package on APFS and run the same packaging function in the macOS
fixture. Preserve the theme names and keep both signature checks.
