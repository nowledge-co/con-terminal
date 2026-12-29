# Direct installer replacement failures

## Finding

The 1.0 review found that rerunning the Windows bootstrapper stopped every
process named con-app and removed the installation directory. macOS removed
an existing bundle before copying its successor. Linux committed the app
before staging its companion. A failed copy could leave the installation
missing or leave the two executables at different versions.

## Cause

The first-install scripts assumed a clean destination even on repeat use.
Checksum handling was optional or absent. The release gate matched fragments
of filenames and could miss a missing digest or a similarly named file.

## Changes

Resolve a single release and require one exact SHA-256 entry per artifact.
On macOS verify the distribution identity before and after copying, then
swap bundles on the destination volume. On Windows and Linux stage the
pair, respect installation locks and restore originals on ordinary replacement
failure. Keep unrelated files. Never terminate a running process to reinstall.

## Limits and lessons

Use disposable real files and exercise failure on the second replacement.
Test the piped scripts independently of the signed app updater. Checksums
from the same release do not establish independent publisher authenticity.
A forced shutdown can leave a staging directory. Preserve it for recovery
and refuse to overwrite it on retry. Two separate executable renames do
not constitute a crash-atomic pair.
