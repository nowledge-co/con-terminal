# Late drafts could compete with a newer installer

A release rehearsal found that the finalizer compared platform build numbers
only after making a draft public. A delayed draft could request GitHub Latest
even when the canonical feeds already contained a newer patch. A conflicting
enclosure for an existing build could also surface only after promotion.
No public Stable release was involved.

Preflight all five staged feeds against the checked-out publication tree.
Reject a conflict before promotion. Suppress Latest for an older draft and
keep Dev and post-cutover Beta releases marked as prereleases. Recheck after
fetching the deployment branch on every publish attempt.

The regression runs the first Stable, a newer patch, a delayed patch and
the next Beta twice each against temporary Git repositories. It checks both
installers, ten feed histories and the requested GitHub flags. A separate
test invokes the real shell gate with synthetic Stable release metadata.
This does not serialize independent GitHub and Pages writes. Avoid overlapping
cutovers and verify Latest after publishing.
