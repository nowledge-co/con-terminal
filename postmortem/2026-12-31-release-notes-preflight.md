# Release notes could fail after draft promotion

Review of the 1.0 publication sequence found a failure window. No affected
public release was observed.

The finalizer made the draft public before reading the tagged changelog.
A missing Git object, rendering error or XML control character could leave
GitHub ahead of the updater feeds. ElementTree can serialize text that an
XML reader will reject.

Read and render the tagged notes before promotion. Parse the resulting
feed bytes for every architecture before publishing. Keep anonymous
download probes after publication because a private draft cannot prove
public availability. Keep legacy notes fallback and Dev behavior intact.

Regression tests inject a failed Git read and invalid XML in both Stable
and Beta. Neither case may promote the draft, probe downloads or write
canonical feeds. Rehearsals should separate local preparation failures
from checks that require a public download.
