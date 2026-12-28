# Private file replacement on Windows

## What happened

Review for #666 found that an interrupted Windows save could leave a
configuration or history file missing from its normal path. The old bytes
could still exist under a temporary backup name. This finding does not
establish the cause of the historical macOS report in #218.

## Cause

The writer renamed the destination to a backup before moving the completed
temporary file into place. A crash between renames skipped rollback. A
directory at the destination could itself be moved aside. On all platforms,
a failed final rename could leave a temporary copy behind.

## Fix

Create a unique sibling with exclusive creation, write and sync the bytes,
close the file, then use one standard library rename over the destination.
Never remove the old path first. Only attempt temporary cleanup after
successful creation. Existing configuration symlinks still resolve to the
managed file.

## Verification and limits

An isolated directory fixture checks a rejected replacement. A Windows
fixture holds a file with sharing disabled, checks that failure preserves
the original and leaves no temporary file, then retries after closing it.
These tests do not simulate power loss or coordinate concurrent writers.
Last-good backups and cross-process ownership remain separate #666 work.
