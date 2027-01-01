# macOS release ZIP lacked its notarization ticket

Both public 1.0.2 macOS ZIPs contained correctly signed binaries but lacked
a stapled ticket. On Apple silicon, Gatekeeper accepted the app online,
while syspolicy_check distribution reported a fatal missing ticket. An
offline first launch cannot rely on online lookup. The arm64 DMG and its
app passed ticket validation. This does not explain every launch failure.

The release script uploaded the distribution ZIP to Apple, then stapled
the source bundle before creating the DMG. Checking the source and
comparing the two executables and Info.plist missed the stale archive.

Use a temporary submission ZIP. After stapling, create the public ZIP
and check the signature and ticket inside the extracted archive. Check
the mounted app as well. Repeat this check on shipping artifacts, even
when a local launch works.

Repackaging the two original signed apps with their existing Apple tickets
passed stapler, Gatekeeper and distribution checks on Apple silicon.
The arm64 rebuild also answered an isolated CLI identify request.
