# Direct installer could replace a Homebrew app

Review of the 1.0 channel switch found that the direct installer protected
the CLI symlink but could replace the bundle behind it. The same channel
has the same signing identity and destination under either installer, so
signature verification alone cannot establish ownership.

The macOS script now checks the versioned Caskroom app symlink before
downloading the DMG and again before replacement. A link to this destination
blocks replacement even if the app is temporarily missing. A cask installed
in a separate app directory does not claim the default destination. No brew
command or third-party executable is needed for detection.

The check covers the standard Intel and Apple silicon prefixes and an
exported HOMEBREW_PREFIX. It cannot detect a missing receipt or an unknown
custom prefix. Do not run different installers concurrently. Exercise actual
Homebrew installs as well as CLI link fixtures when changing this boundary.
