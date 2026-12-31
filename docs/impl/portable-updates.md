# Portable updates

macOS keeps Sparkle. Windows and Linux share the UI-independent con-update Rust
crate and use a copy of the installed con-cli as an out-of-process replacement
helper. Application updates never download or execute install.ps1/install.sh.
Those scripts remain first-install entry points.

## Desktop channels

A routine Windows or Linux check compares the full release version embedded in
the installed binary with the appcast item. Stable accepts final X.Y.Z versions
and Beta accepts X.Y.Z-beta.N. A larger version in another channel is a feed
error, even for a manual check. RC, Dev and build metadata are not public
desktop update targets. The verified archive must still match the feed identity.

Ignore superseded or unrelated downloads without deleting them. An interrupted
transaction takes priority over newer downloads. Its exact version may be
retried because the app and CLI can be at different replacement steps. Conflicting
journals block replacement and retain the backups for recovery.

### Switching channels (#671)

Settings offers a switch only to a strictly newer release from the other
channel on a direct portable installation with a verification key and an
installation lock. Parse both the notes and the candidate from the same
appcast response. Store the selection in memory alongside the prepared
download. Bind both Restart and Discard to the displayed selection so a
stale window cannot approve a different channel. Never infer user intent
from a saved plan. macOS and package-managed installs retain previews only.

For a switch, the parent compares the entire selected release with the
prepared one and passes its version and public signature to the copied CLI.
The CLI checks both fields against the staged plan, rejects same-channel or
older targets and verifies the archive and signed identity before acknowledging.
Both sides derive the acknowledgment and exit markers from the stage, version,
signature, byte count and phase. This detects a changed plan across handoff.
The markers coordinate local processes under the same account. They are
not an authorization boundary against other programs running as that user.

A cancelled switch never becomes a routine download. After rollback, remove
the journal only once restoration has succeeded. An unresolved interruption
from another channel blocks automatic installation and requires the explicit
choice again. After a new selection, `recover_channel_switch` looks for a single
interrupted transaction matching that exact release. A normal download, a
different selection, a malformed marker or a failed signature check cannot
authorize recovery. Hide Discard during recovery. Preserve
the original app and CLI backups when recovery cannot proceed.

### User-facing switch requirements

Keep the channel local to the installation. After the first public stable
release, default new installs to Stable and keep existing Beta users on Beta
until they choose otherwise. In Settings, show the installed channel and
version separately from a requested change. Preview the actual destination
version, release notes and restart consequences before confirmation. If Stable
is behind, show its version and allow another manual preview later. Never silently downgrade or let a scheduled check approve a migration.

A channel change must verify the signed destination and preserve the previous
installation until the new one launches. Check CLI resolution, credentials,
history, sessions, config and mobile pairing with isolated data. Treat macOS
as a handoff between distinct bundle identifiers with possible permission
prompts. Do not redirect Sparkle to a different bundle. For package-managed
installs, refer users to their package manager. The desktop choice must not
change TestFlight enrollment or Android distribution.

## Backend decision

Reviewed primary sources:

- [WinSparkle](https://github.com/vslavik/winsparkle) supports the appcast and
  Ed25519 contract, but brings its own native UI and installer handoff.
- [LinSparkle](https://github.com/medcelerate/LinSparkle) is Rust and speaks
  compatible appcasts, but targets AppImage distribution and has a Slint UI.
- [Velopack](https://github.com/velopack/velopack) offers a Rust SDK and managed
  packaging, but adopts its own package/feed layout; migration would need a
  separate installation-format project.
- [self_update](https://docs.rs/self_update/) offers executable/bundle updates,
  but does not supply our appcast, session shutdown, paired CLI, or existing
  installation-ownership contract.

Keep the signed artifacts and native macOS integration. Use established crates
for XML, SemVer, Ed25519 and archive decoding, with a narrow con-owned lifecycle.
Do not add another UI toolkit or replace all platform packaging for this feature.

## Ownership

Only canonical, nonsymlinked legacy per-user installs are adopted automatically:
Windows LOCALAPPDATA/Programs/con-terminal and Linux HOME/.local/bin. Unknown
portable layouts, symlinked launchers, system installs and package-manager
installs remain externally managed. Flatpak is detected before adoption and
points to its software manager/Flatpak. Never elevate, bypass a package manager,
or create a second installation to make an update appear successful.

## Update consent

Checking, downloading, installing and restarting are separate decisions. Keep
background checks enabled by default for existing behavior, but expose a
persistent off switch in Settings → General → Updates. Manual checks continue
working while automatic checks are off. The switch applies immediately and is
not part of the configuration Save/Discard draft.

macOS reads/writes Sparkle's `automaticallyChecksForUpdates` on the main thread;
never duplicate that preference in con's config or reset it on startup. Bundle
policy sets `SUAllowsAutomaticUpdates=false` and `SUAutomaticallyUpdate=false`,
so every installation requires a user decision, including with a previously
stored automatic-install preference. The policy does not overwrite that stored
preference. Use the public setter only for an explicit settings change.

Portable clients store only their check preference in con-owned
`update-preferences.json`, atomically before changing the in-memory value. An
absent file preserves the existing enabled default; unreadable/malformed data
fails closed for background checks. Reject automatic checks before network
admission when off, cancel an active automatic fetch, and suppress its result.
Do not cancel a user-initiated check or download when this switch changes.
Downloading still requires its own button, and replacement/restart requires the
separate explicit action and helper commit token described below.

## Request and preparation

The first appcast item supplies version, URL, size, signature and release notes
as one record. XML parsing respects the Sparkle namespace. Reject missing or
malformed signatures, non-HTTPS URLs, unsupported target suffixes, invalid
versions and oversized responses. A manual check can revisit a skipped version;
automatic checks respect the stored skip preference.

A unique private directory inside the installation holds staging. Download
without exiting; expose progress and cancellation. A per-installation download
lock prevents concurrent preparation. Enforce response bounds, verify the full
Ed25519 signature with a build-time public key, then extract only the application,
companion CLI and update.json identity. Reject links, traversal, duplicate
binaries and excessive expansion. Signed identity protocol 1 binds the target
version, OS and architecture to the payload, preventing a feed label from
presenting a different signed archive as a newer version.

Release workflows provide the same public key to app and CLI builds and include
update.json before signing archives. A build without a key cannot apply updates.
Old clients can still consume the archives; new updaters fail closed on legacy
archives lacking signed identity.

## Handoff and replacement

Restart is a separate explicit action after verification. Its explanation warns
that running terminals/agents close; conversation recovery follows existing
settings and does not promise process continuity.

Copy the installed CLI into staging, launch it without a console, and require
its ready acknowledgment before requesting normal application exit. The helper
re-verifies the archive and extracts fresh files; cached unpacked executables
are not trusted. A shared installation lock remains held by every running new
client. The helper waits for exclusive ownership with a deadline rather than
killing another instance. An explicit commit token authorizes replacement.
Before retrying, clear old acknowledgment, commit and error markers under the
helper lock. Stop if any marker cannot be cleared. Both peers check marker
contents. Only an installation or completed rollback in the current attempt
can request relaunch. A journal left by an earlier attempt cannot.

Save all current windows' tab snapshots to a con-owned pre-update recovery file
before teardown. On the next launch, restore it through the normal Session
persistence format. The current session format restores these tabs into one
window; this feature does not introduce persisted multi-window geometry.
The separate live command-history journal remains authoritative and is not
rewritten by layout restoration. Never touch native agent profiles or shell
history for updating.

Back up each binary completely and sync it before atomic replacement. Keep a
write-ahead journal and both originals until completion. If replacing the second
file fails, restore both originals. Recovery of an interrupted journal precedes
another transaction under the same exclusive lock. Only the current re-verified
plan can authorize recovery; directory-name prefixes never authorize replacing
binaries or deleting a directory. A cached prepared download
can be resumed after restarting con. A failed process launch restores originals
when exclusive ownership can be obtained. Clear the completion marker before
trying to reacquire the lock so startup cleanup retains the backups on
contention. Restart either version from the home directory with detached
standard streams. After replacement the detached helper retains its stage lock
for up to three seconds while watching the new process. An observed nonzero
exit or signal in that interval follows the same recovery path as a failed
spawn. Normal exit (including a handoff), loss of observation and a process
still running at the deadline never trigger rollback. This catches early
startup failures without claiming readiness or monitoring later crashes.
Cleanup skips any completed stage whose helper lock cannot be opened or acquired.

The helper relaunches the app without shell interpolation. Results survive in
.con-update-result for Settings on the next start. Successful stage cleanup
renames the directory out of the recovery namespace before removing it; a
partially removed success marker must never turn a completed update into a
rollback. Never clean an active helper's staging directory.

## UI

Settings → Updates shows target-version notes using system prose typography,
semantic heading/body/credit roles, bounded scrolling and a full changelog link.
Downloaded HTML is converted to inert structured text, not executed.
Download, Cancel, Skip this version, Restart and update, and manual checks share
one state machine. No installation console or disappearing application during
download. macOS keeps Sparkle's own native UI and lifecycle.

## Verification

`bash scripts/macos/test-update-preferences.sh` exercises the actual Objective-C
bridge against a real Sparkle.framework (override `SPARKLE_FRAMEWORK` when needed).
It creates and removes a disposable app and defaults domain, does not check a
production feed, and verifies that manual checks remain available when automatic
checks are off, preferences persist in Sparkle's defaults, and bundle policy
blocks silent downloads despite an old stored opt-in. macOS release builds run
this against their downloaded framework before packaging.

Run con-update tests on Windows and Linux as well as the host platform, and the
affected con-cli and con app suites. Test signature/identity mismatches, wrong
architecture, archive ambiguity, cancellation, installation ownership, shared
locks, a signed handoff, second-file rollback and interrupted recovery. Use only
temporary installations. Native macOS UI previews exercise the portable reading
surface through a debug-only fixture; they do not certify Windows/Linux runtime
behavior. No production updater endpoint or live installation is modified by
local tests.

### Native subprocess smoke

The reproducible fixture copies its own executable into a temporary installation,
signs a ZIP/tar containing a paired replacement, launches the actual copied
helper, holds a live-instance lock, authorizes exit, and checks executable
relaunch, both replacement bytes, unrelated-file retention and cleanup.
It also blocks the CLI backup after replacing the application and tests a
signed executable rejected at spawn. A third case launches a replacement
that locks the installation, scans pending updates and exits with code 42.
In all three cases the restored application
must run with the original companion, acquire the shared installation lock
and report its own executable identity and working directory. It never
uses a real installation, production signing key, updater endpoint or user data.
Two additional cases exercise exit and recovery. Exiting without renewed
consent must leave the pair unchanged, retain a retryable download and start
no application. For an interruption after the first rename, the fixture seeds
the exact on-disk intermediate state and blocks the next CLI backup. Rollback
must restore the original pair, including the pre-interruption application.

Run it in a shell-local environment with this disposable public key:

```sh
CON_SPARKLE_PUBLIC_ED_KEY=Zs1gi5KLiOUODv6qM/rxxDzv4HKUsLh+n+CrpqPPdjM= \
CON_RELEASE_VERSION=0.1.0-beta.173 \
cargo run -p con-update --example transaction_smoke
```

Repeat with `CON_RELEASE_VERSION=1.0.0` to exercise a synthetic 1.0.1 patch.
Both runs check that a routine update rejects a different channel. Save the
first executable before rebuilding. Run that Beta executable with the path
to the Stable executable as its only argument to test an interrupted switch.
The new app discovers the journal and requests a retry from the old CLI.
The copied helper checks the exact version, signature and unfinished journal
before acknowledging. An explicit restart is still required. Both binaries
must implement this protocol. A legacy helper can refuse the retry, in which
case the app stays open and the backups remain available.

For a patch with two distinct builds, save the 1.0.0 executable as well.
Build the same example with the disposable key and
`CON_RELEASE_VERSION=1.0.1` using `cargo build --locked -p con-update
--example transaction_smoke`. Pass its path as the only argument to the
saved 1.0.0 executable. It checks the running version after an upgrade,
after an interrupted replacement with a 1.0.0 CLI, and after a 1.0.1
startup failure that must relaunch 1.0.0. Both installed files must match
the expected build byte for byte.

On PowerShell, set the two environment variables for the command's process before
running the same cargo command. Portable CI runs this on both Windows and Linux.
The fixture validates native process/file lifecycle, not a full graphical app
update or display-server behavior.

On 2026-11-08 the same fixture source was run on Windows 11 Pro (Rust 1.97)
and Ubuntu 24.04 under WSL2, in isolated directories. Both passed the 17 updater
and 3 path tests and the real subprocess smoke, including another running
installed executable holding the lock, paired replacement and executable
relaunch. This certifies the native filesystem/process transaction on those
hosts, not the full Windows/Linux graphical Settings-to-update lifecycle.


### Cancel a real package before replacement

For a host-native check on Windows or Linux, use an isolated target directory,
set `CON_SPARKLE_PUBLIC_ED_KEY` from a trusted installed release and set
`CON_RELEASE_VERSION` to an earlier fixture version on the opposite channel
(for example `0.0.9` for a 0.1.0 Beta archive). Use an appcast whose first
item corresponds to the downloaded host archive. The command reads local
files and creates a temporary installation.

```sh
cargo run --release --locked -p con-update --example cancel_signed_package -- feed.xml archive
```

Use an optimized build. Unoptimized archive decoding can exceed the normal
15-second handoff deadline on a full Windows package. The test verifies the signature and signed identity, starts a copy of the
test helper, then withholds the commit receipt. Both installed files must
remain unchanged. No executable in the release archive runs. This checks
the pre-restart path only. Test replacement and rollback with the disposable
fixtures above.
