# Package manager cutover review

Before the first Stable release we found that pushing a tag could publish a
Stable Flatpak while another platform was still under review. The Homebrew
job accepted a single DMG for a two-architecture cask. We found no broken
public Stable install. Both beta.256 cask digests matched the public assets.

The Flatpak job now starts from the finalizer for Stable, checks the published
release against all canonical feed heads and records successful deployment
in the same commit as the site. Homebrew requires two exact, nonempty files,
a configured tap credential and valid Ruby before pushing. The fixture uses a
local Git remote to exercise the actual write path and late retries.

Check the package repositories themselves when rehearsing releases. Success
of the desktop build alone cannot establish that those channels are current.
