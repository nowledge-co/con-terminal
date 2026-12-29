# Portable update retry markers

## Finding

During the 1.0 review we found two failure paths in the Windows and Linux
helper. A retry could continue if an old acknowledgment or commit could not
be removed. A helper timing out on the installation lock could also relaunch
con if a previous attempt had left a journal. We have no field report of
data loss from these paths.

## Cause and fix

The parent ignored all marker deletion errors. Both processes accepted file
presence, and the relaunch decision inferred this attempt's progress from
durable files that survive retries.

Only a missing marker is harmless during reset. Check regular files and
their expected contents before accepting readiness or commit. Request a
restart in memory only after completing installation or restoring the pair.
Keep the journal on disk for crash recovery under the installation lock.

## Verification and lesson

Exercise cancellation, malformed markers, reset failure and a lock timeout
with an existing journal. Preserve both binaries and suppress relaunch. Run
the paired executable smoke for success, rollback and launch failure too.
A recovery journal must never double as permission to start a process.
