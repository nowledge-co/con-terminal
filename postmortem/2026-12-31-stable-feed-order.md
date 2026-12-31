# Stable release ordering

During preflight we found that a delayed build of an older tag could lead a
Stable feed. No Stable release had shipped. The finalizer sorted by the build
counter alone, which tracks build time and can differ across platforms.

Before opening a draft and again before writing feeds, compare each candidate
with every retained entry on its platform. Version and build must agree on
whether the entry is older, identical or newer. Exact replays still require
the original enclosure. An older build can fill a gap without becoming Latest.
Beta has its own counters and macOS Beta builds can share a short version.

When rehearsing a patch, include delayed builds and numeric boundaries such
as 1.0.9 to 1.0.10 alongside the normal first release and replay.
