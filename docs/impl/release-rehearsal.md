# Desktop release rehearsal

Run the offline RC exercise from a checkout. It uses the shipping XML
generator, notes renderer and feed merge with throwaway bytes, a temporary
Ed25519 signing key and non-routable example links.

```sh
uv run --no-project --with cryptography python scripts/release/rehearse_rc.py v1.0.0-rc.1
```

Portable CI runs this check on Linux. It checks all five target names,
version fields, signatures, release notes and conflicting replays. The
installer fixtures reject explicit RC pins. Workflow policy tests check
that pushing an RC tag cannot trigger public delivery, including Flatpak,
mobile and website rebuilds.

The five filenames describe a proposed matrix. No app is compiled, no
distribution credentials are used and no public tag, feed, cask, Flatpak,
mobile build or installer is changed. Public finalization must still reject
RC tags. Do not tag an RC until a separate staging and signing policy exists.

## Native preflight before the first Stable tag

Run the three release workflows manually from main at the same commit.
Record the main SHA before dispatch and compare it with each run's head SHA.
A green run on another revision does not qualify that candidate.

```sh
gh api repos/nowledge-co/con-terminal/commits/main --jq .sha
for platform in windows linux macos; do
  gh workflow run "release-$platform.yml" --ref main
done
```

Check Windows x86_64 and Linux x86_64 and arm64 package verification,
plus both macOS packages and the Apple silicon handoff. Manual runs use
1.0.0 Stable metadata. Portable packages stay on the runners and never
reach the signing or publication jobs. macOS notarizes the test apps.
The public release, appcast jobs and automatic finalization must be skipped.
These runs do not attest the eventual tag's payload signatures. The
release gate below still verifies those separately.

## Stable package gate

Before promoting a final desktop tag, the finalizer downloads all seven
packages and four checksum files to a temporary directory. It checks the
draft tag, GitHub digests, archive identities, the five single-item staged
feeds and their signatures against the configured public key. Release notes
are added later. The public audit still requires them.

Both audits read the app and CLI machine headers inside each ZIP or
tarball. They require thin 64-bit Mach-O on macOS, ELF64 on Linux and
x86-64 PE32+ on Windows, matching the target architecture. This catches a
wrong binary inside a correctly named, signed package. Header checks do
not replace launching the app or inspecting the DMG.

Use `uv run --no-project --with cryptography python scripts/release/test-stable-matrix.py`
to exercise a first release, patch and replay with disposable keys, test
archives and placeholder executables. This cannot establish Apple
notarization, OS launch behavior or public download availability. The
extra download step runs only for Stable, leaving Beta and Dev unchanged.

## Audit actual downloads

Use the release currently at the head of all five feeds. For an older release
supply archived feed snapshots from that release instead. Use a trusted
existing installation for the public key, independent of the files under test.
Run the audit from the release source revision. It reads the CLI inside each
ZIP or tar archive and compares embedded notices with the source files,
accepting LF or CRLF. It never launches an archive member. The CLI includes
eight common notices and Sparkle on macOS. This test covers the named assets
and runtimes only. Review the dependency inventory and DMG separately.

```sh
tag=v0.1.0-beta.256
dir=$(mktemp -d)
gh release view "$tag" --json tagName,assets > "$dir/release.json"
gh release download "$tag" -D "$dir"
for platform in linux-arm64 linux-x86_64 windows-x86_64 macos-arm64 macos-x86_64; do
  curl -fsSL "https://con-releases.nowledge.co/appcast/beta-$platform.xml" -o "$dir/beta-$platform.xml"
done
key=$(/usr/libexec/PlistBuddy -c 'Print SUPublicEDKey' '/Applications/con Beta.app/Contents/Info.plist')
uv run --no-project --with cryptography python scripts/release/audit_bundle.py "$dir" --public-key "$key"
```

Require all seven GitHub asset digests and release checksums, five signed
enclosures, descending build numbers within each feed, matching release
notes and paired executables. Compare Windows/Linux update identities and
macOS ZIP bundle identifiers, feed URLs, versions and public keys. The DMG
signature check here uses Sparkle. Check Apple code signing and notarization
separately. Do not equate platform build counters or infer mobile build
numbers from them. Delete the temporary directory after recording results.

On 30 December all seven beta.256 packages passed the public audit. Both
macOS builds were 266, both Linux builds were 229 and Windows was 238.
Both DMGs passed code signing and stapling checks. Their app and CLI
executables matched the ZIPs. On Windows x64, the downloaded app and CLI
had 31 and 9 DLL imports respectively, with no dynamic VC runtime dependency.

Before upload, run the packaged CLI with `--help` and compare `--version`
with the release version. Test the extracted Windows ZIP for runtime imports.
The published beta.256 CLI passed on Windows x64, Ubuntu 24.04 x64 under
WSL and macOS arm64. All three rejected a beta.255 version expectation.
These checks cover loader and version errors. They do not exercise GUI startup.

On 30 December the beta.255 downloads passed with the published feed source
at `1b6b0fab`. Both macOS builds were 265, both Linux builds were 228 and
Windows was 237. The public endpoint briefly served older feeds during the
check. Confirm the public responses separately before announcing availability
through automatic updates.

On 30 December the beta.254 audit found macOS build 264 on both architectures,
Linux build 227 on both and Windows build 236. All signatures verified.
Negative checks rejected changed versions, stale builds and bad signatures.

## Rehearse first Stable and delayed patches

Run `python3 scripts/release/test-publication.py` with Git, Bash and jq.
The cutover test publishes fixtures into a temporary bare Git repository
in this order: 1.0.0, 1.0.2, delayed 1.0.1 and 1.1.0-beta.1. It repeats each
finalization. Check that both installers and five Stable feeds stay on
1.0.2, the five Beta feeds advance independently and the late draft cannot
request Latest. GitHub and download responses are simulated.

The finalizer refreshes the Pages checkout before making a draft public.
Before a Beta can take Latest or update installers, it checks local and remote
Stable tags if no canonical Stable feed exists. A remote lookup failure blocks
that decision. Retry the finalizer for the same immutable tag.

For the live cutover, finish any earlier publication first. Check GitHub
Latest, both installer scripts and the five signed downloads after the
first Stable and again after the following Beta. A concurrent release can
change remote state between the draft check and GitHub publication.

## Signed Beta continuity check, 31 December 2026

The source at 987510e6 was tested with the public beta.255 and beta.256
artifacts, in that order and back to beta.255. All six package checksums
matched. The Windows and Linux x86_64 archives also passed Ed25519
verification with the public key from a separate installed Mac app.

- On macOS arm64, the installer used local DMGs with stapled tickets and
  disposable destinations. The signed app relaunched with the original
  layout, focus, mobile IDs, input history and conversation records.
- On Windows x64, the PowerShell installer pair replacement ran on a
  temporary NTFS directory. Holding the CLI open denied the second replace.
  Both original binaries matched byte for byte after recovery. A subsequent
  install and downgrade matched their respective archives.
- On Ubuntu 24.04 under WSL, the Linux installer ran with a temporary home
  and local package responses. Both installed executables matched the
  archives at all three steps. Windows and Linux ran the CLI version check,
  without launching desktop windows.

Repeat with signed Stable packages before cutover. This run did not test
live phone authentication, production update prompts, a channel switch
or Authenticode. Signing an archive does not sign its individual PE files.

## Rehearse macOS signing before 1.0

Dispatch `gh workflow run release-macos.yml --ref main` once from the
reviewed main revision. This submits both architectures to Apple using the
release credentials and consumes a workflow build number. The test uses the
Stable bundle identity and version 1.0.0. Only the unsigned intermediate
bundle is retained for the native-to-packaging job handoff.

Check both package jobs for signature verification, ticket validation and
the archive checks. On arm64 the manual job removes signing credentials
and installs the pinned beta.256 DMG, the newly notarized Stable DMG and
then Beta again inside a temporary home. The test launches each installed
app directly and verifies the CLI link, layout, focus, mobile IDs, input
history and conversation files. It then opens both installed channels in
both launch orders and checks that only one process writes the saved state.
The Homebrew exercise below uses the same two images with a separate home.
This run does not exercise Intel launches,
Gatekeeper prompts or Sparkle delivery. The signed upload, publication and appcast jobs must be
skipped. A manual workflow run must not enter public finalization. Do not
promote this build or use its run number for a subsequent release. A real
tag builds fresh packages. This rehearsal does not test phone pairing or
a production Sparkle update.

## Check package managers before cutover

Run `brew ruby scripts/macos/test-homebrew-cask.rb` on macOS. It publishes to
a disposable local Git remote and loads both casks for Intel and Apple silicon.

On Apple silicon, run the following with two trusted, stapled arm64 DMGs.
Keep the original release filenames. The script copies Homebrew into a
temporary prefix and redirects the generated casks to the local images.
It checks app identity, CLI selection in a running zsh and a fresh zsh,
ordinary uninstall and a configuration sentinel. The first command removes
Beta before installing Stable and reverses the switch. The second upgrades
Beta in place, then removes it and reinstalls the older Beta.

```sh
python3 scripts/macos/test-homebrew-switch.py "$BETA_DMG" "$STABLE_DMG"
python3 scripts/macos/test-homebrew-switch.py --upgrade-beta "$OLD_BETA_DMG" "$BETA_DMG"
```

For a public release, check the matching cask in
[the tap](https://github.com/nowledge-co/homebrew-tap). Compare both download
URLs and SHA-256 values with the release. Stable owns `con` and Beta owns
`con-beta`. They conflict because both link `con-cli`. Keep Beta installed
until the user chooses to switch. Never use `--zap` as a migration step.

A Stable tag starts the desktop builds. After publication, the finalizer
dispatches Publish Flatpak Repo at the same tag. Check the child run separately.
It requires a public Stable release and the matching first entry in all five
canonical feeds. The deploy commit records `flatpak-stable-tag` beside the
repository. A repeated dispatch for that tag skips the builds. If dispatch
fails, select the current published Stable tag in the Flatpak workflow to
retry. Selecting main builds unstable. Beta and Dev still build on tag push.

## Sparkle patch and recovery on macOS

Run from a logged-in macOS desktop with Xcode available. The first command
fetches the checksum-pinned framework. The patch itself stays on loopback.

```sh
bash scripts/sparkle/download.sh
uv run --no-project --with cryptography==45.0.3 python scripts/macos/test-sparkle-patch.py
```

A disposable app with a unique bundle identifier uses the real Sparkle
updater, a scripted user driver, an ad hoc app signature and a temporary
Ed25519 key. The test verifies that declining leaves 1.0.0 installed without
a DMG request, a wrong signature fails validation, and a valid retry installs
and launches 1.0.1. A separate run simulates a startup failure after replacement.
The test operator restores a saved copy and verifies 1.0.0 launches again.

Sparkle did not restore the previous version automatically in this exercise.
For a real failed launch, quit the affected app and reinstall the previous
verified DMG from the same channel. Keep the profile and CLI ownership intact.
This fixture does not validate production signing, the public CDN, or native
consent UI. Check those separately before announcing an update.
