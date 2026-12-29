# Portable update channels

During the 1.0 rehearsal we found that the portable client relied on the feed
URL to select a channel. We have no evidence of an unintended migration.

SemVer orders a final release above its prereleases. A higher minor beta also
outranks an older stable release. Both can be legitimately signed, so checking
the signature and comparing versions alone allowed a misrouted feed to propose
a channel change. The old recovery exception also accepted any journal as a
reason to bypass the version check.

Ordinary checks, downloads, staged plans and the installed helper now enforce
the same channel. Recovery can retry the exact target but cannot move backwards.
Keep migration consent separate from ordinary restart consent. Rehearse with
both channels present in the same installation directory and verify that
conflicts preserve backups.
