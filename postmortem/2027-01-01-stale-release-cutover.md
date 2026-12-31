# Beta finalization could miss a new Stable release

A pre-1.0 review found a timing gap. A Beta finalizer could start before
the first Stable tag, wait for other builds and then promote the Beta using
the old tag list and Pages checkout. The later Pages retry protected files
but could not undo GitHub release metadata. No public Stable release was
affected.

Refresh the isolated Pages checkout before promotion. If no canonical Stable
feed or local Stable tag exists, query remote tags before granting Beta the
default channel. Keep the checks on installer retries. Two offline Git tests
create the tag and publish the feeds independently after checkout.

GitHub release edits and Git pushes are separate transactions. Continue to
serialize the first public cutover and verify Latest after the next Beta.
