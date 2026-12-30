# Missing staged app could discard the previous macOS installation

During an isolated installer rehearsal, moving the candidate away and failing
the final rename left the destination empty. The EXIT trap inferred success
from the absence of the staged app and removed the directory containing the
only previous copy.

Commit only after verifying both executables and the signing identity at the
final path. Before that point, restore the previous bundle when the destination
is free. If another object occupies it, retain the backup and print its path.
A force-killed installer can still leave a staging directory for manual review.

Keep regression cases for a lost staging directory, an occupied destination
and an incomplete final bundle. Check the old files as well as the exit code.
