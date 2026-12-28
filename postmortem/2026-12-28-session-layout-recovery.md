# A fallback workspace could overwrite the layout it failed to load

## What happened

Review for #666 found a destructive path in startup and update recovery.
A truncated layout could open as a fresh window. The next background save
could replace the damaged but potentially recoverable file. No user data was
used to reproduce this.

## Cause

The loader treated some filesystem errors as absence. Callers discarded
other errors. Atomic replacement protected the new bytes but did not check
whether the previous layout was safe to replace. Update recovery bypassed
the loader and a second restart could overwrite the pending snapshot.

## Fix and verification

Check the destination before saving and retain failed snapshots. Publish
restart snapshots without clobbering existing files. Isolated fixtures cover
malformed data, non-files, retry after repair, cancelled authorization and
a second update attempt. See the configuration guide for recovery steps.

## Lesson

Test the write after a failed read, including the next update attempt.
Checking the current file cannot arbitrate two simultaneous writers.
Cross-process ownership and bounded backups remain tracked in #666.
