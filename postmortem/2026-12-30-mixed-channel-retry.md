# Interrupted channel switch with an older CLI

The portable installer replaces the app first. An interruption can leave a
Stable app with the Beta helper. The new app recognizes a retry of its own
version, but the old helper rejects an ordinary request across channels.
The channel switch is still unavailable in production Settings.

The app now identifies an exact retry separately. The helper checks the
unfinished journal, version and signature, then verifies the signed archive
and waits for the normal exit authorization. A newer installed helper refuses
a downgrade.

Use two separately built executables in the subprocess test. Changing only
the bytes at the end of a fixture did not change its compiled channel.
