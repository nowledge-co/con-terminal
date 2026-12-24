# Codex workspace discovery timed out during multi-pane restore

## What happened

On restart several terminals showed a failed Codex account read followed by
two backtraces. The saved conversation was still present.

## Cause

Codex 0.180.0 limits its workspace routing read to 15 seconds. Independent
terminal clients can all start this work together. A slow loopback account
service reproduced the failure with just one client. We cannot attribute the
reported network delay to concurrency alone. The helper treated every native
exit alike and inherited verbose error reporting from the desktop.

## Fix

Give the focused surface a head start and share two short-lived startup
slots across helpers. Keep the shell occupied by the same helper through
a single bounded retry. Require the exact startup diagnostic, normal exit
code 1, foreground ownership and no evidence of an active writer. Recheck
the saved store and transcript. Leave all other diagnostics and prompts
visible and offer the existing manual resume action. No transcript or
diagnostic is recorded by the scheduler.

## Lessons

Process creation and session confirmation are different events. Never hold
a slot until the next user turn. Never retry based on generic exit status,
an arbitrary network error, or text scraped from the terminal display.
Test both a delayed account service and a permanently unavailable one.
