# Flatpak publication collided with an appcast push

In beta.246 the Windows updater committed to gh-pages after Flatpak checked
out the site but before it pushed. Run 52143363415 built both bundles, then
Git rejected the stale site update. The Flatpak concurrency group serializes
only Flatpak jobs. Appcast staging uses platform-specific groups.

Publish only the flatpak subtree over the current site, retain existing files,
and rebase the publication commit on concurrent pushes with bounded retries.
Conflicting edits still stop the deployment. Retry only the failed deploy job
while the site artifact is available.

A local shallow clone and a second writer in a pre-push hook reproduced the
ref-lock rejection. After retry, the appcast, prior Flatpak file and new file
were all present. Repeating deployment produced no further commit.
