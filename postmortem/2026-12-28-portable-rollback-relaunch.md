# Portable update rollback could lose recovery state

## What happened

During #666 validation the signed disposable helper restored both previous
executables when the operating system rejected the replacement, but restarted
the previous application in the helper's working directory. The normal update
path used the user's home directory. The helper silently ignored a second
launch failure.

## Cause

The recovery path had its own launch command. It also kept the completion
marker until after reacquiring the installation lock and restoring backups.
If another instance held the lock, a subsequent startup could clean the
completed stage and discard the only rollback copies. No loss of user data was
reported.

## Fix

Remove the completion marker before attempting launch-failure rollback. Keep
the backups available for the next verified helper if exclusive access is
unavailable. Use the same launch routine for either version, report failures
to the next app, and avoid a second rollback when replacement had already
failed. A status-file write failure must not prevent restarting restored code.

## Verification

The subprocess fixture exercises a normal update, a blocked CLI backup, and a
signed application with a missing interpreter. The relaunched executable
checks its own identity and working directory. A separate lock contention
test proves a later recovery can restore both originals. This covers errors
reported at process creation. A process that starts and crashes during
initialization requires a separate startup health check.
