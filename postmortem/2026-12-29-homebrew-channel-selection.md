# Homebrew channel selection

The 1.0 rehearsal found that both generated casks queried GitHub Latest.
Once Stable takes that slot, Beta livecheck would report an unrelated version.
Both casks also claimed the same CLI link and listed shared configuration
for removal on zap. No user data loss was observed.

Use each channel's architecture-specific feed, validate the release tag from
its enclosure, declare the CLI conflict and retain shared configuration.
Check generated casks through Homebrew on simulated ARM and Intel before
cutover. Previously installed cask metadata can still contain the old zap
list, so migration instructions must avoid zap.
