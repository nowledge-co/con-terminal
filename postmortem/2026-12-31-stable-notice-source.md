# Stable replay depended on the latest checkout

The 1.0 rehearsal review found that a retry could reject an unchanged,
correctly packaged CLI after an unrelated notice refresh on main. No
public Stable release has been affected.

The audit runs maintained code from main, but its expected notice bytes
were also read from that checkout. The tagged CLI embeds the bytes from
its own revision. The finalizer now passes the full commit it already
verified against the tag and main. Only the fixed asset paths are read
from that commit. Missing files fail the audit. The auditor and required
file list remain on main.

A temporary Git repository test changes a notice after creating signed
fixtures. The current checkout rejects the old payload while the original
commit accepts it. Mutable ref names are rejected. Keep release inputs
separate from the code that validates them.
