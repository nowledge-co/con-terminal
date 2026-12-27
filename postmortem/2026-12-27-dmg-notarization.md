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
