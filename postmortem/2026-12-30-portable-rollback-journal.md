# Completed rollback could block a later channel check

## What happened

While exercising an explicit switch between disposable Beta and Stable
installations, we found that a successful rollback left a replacement journal.
The restored app could classify the destination as an interrupted update from
another channel and block its next update check. Public builds have not offered
this channel switch.

## Cause

The original same-channel retry path allowed a valid newer download with a
journal. The routine feed check correctly rejects a foreign channel. After a
rollback, both backups had already been consumed, so there was nothing left
for recovery to do.

## Fix and verification

Remove the journal under the installation lock only after restoring both
binaries, including the failed-launch path. Preserve it if restoration fails.
Exercise cancellation, a failed second backup, a rejected executable and
another failure after a partial install. Check the next pending scan alongside
the restored bytes and the identity of the relaunched process.

## Lesson

Test a subsequent check from the restored installation. A successful relaunch
alone cannot demonstrate that the next update will work.
