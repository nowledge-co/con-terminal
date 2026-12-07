# macOS release failed while detaching the verification image

The beta.211 Intel macOS job verified the checksums, ZIP bundle and mounted
DMG bundle. Cleanup then tried to delete files on a read-only volume and
failed the job before artifact upload.

The verifier discarded the result of `hdiutil detach` and recursively removed
the mount directory regardless of whether the volume was still there. The
runner log shows the volume was still mounted. The original detach error was
discarded, so its precise cause is unknown.

The verifier now owns its temporary files and read-only mount in a subshell
with an EXIT trap. It tries an ordinary detach and then a forced detach of
its own image. It removes the mount directory only after detaching, using
`rmdir` so cleanup cannot recurse into the volume. If both attempts fail,
the verifier reports the detach failure. The same cleanup runs when an
artifact check fails.
