# Separate launches could overwrite a saved workspace

## What happened

During the #666 review we found a second con process could start with a fresh
window and later save it over a populated workspace. Its history snapshot
could also discard newer commands. We identified the overwrite path in code.
No specific user data loss has been confirmed.

## Cause

The control endpoint probe guided startup only. Each process had an independent
save worker. Both workers could atomically replace the same files, even if
their snapshots came from different points in time.

## Fix

[Process lifetime writer locks](../docs/impl/session-writer-ownership.md)
cover startup, normal saves, close flushes, private resume cleanup and portable
update recovery. A secondary instance never promotes its old snapshot.

## Lessons

Test separate processes as well as separate windows. Verify contention after
replacing the data files and verify reacquisition after abrupt process exit.
A sidecar must stay in place for as long as another launcher may use it.
