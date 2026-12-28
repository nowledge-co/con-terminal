# Hidden portable surfaces still did presentation work

## What happened

The portable visibility hooks were empty. On Linux, background output could
refresh the view snapshot even when its tab was outside the layout. Windows
already skipped painting those tabs but notified GPUI on every output wake.

## Cause

Native host visibility originally mattered only on macOS. The portable paths
also need a distinction between an active PTY and a displayed surface.
Linux additionally polled the same effects in both workspace passes.

## Fix

Keep PTY reads, synchronized output deadlines, notifications, title changes
and exit detection live. Skip presentation work for hidden surfaces and keep
the Linux dirty bit until a visible refresh. Reconcile visibility when the
view actually renders, including split panes that are visible without focus.
On portable tab switches, mark the outgoing tab hidden immediately to avoid
a queued callback hiding a tab selected again before the next frame.

## Verification and lesson

A real Linux shell changes its OSC title, prints a final line and sleeps.
Check that the hidden view retains its previous generation, receives the title
and refreshes once when shown without requiring further output. Do not use
keyboard focus as a proxy for visibility or infer desktop power use from
the cost of a single pump.
