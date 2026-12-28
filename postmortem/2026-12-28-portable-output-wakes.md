# Bound PTY wake notifications

## What happened

Reviewing sparse Windows updates exposed a separate queue risk on Linux.
A paused UI could retain one notification per read. No specific user hang
has been attributed to this queue.

## Cause

The Linux consumer discarded duplicates only after it resumed. A busy producer
could also keep the drain loop busy. Windows maintained a separate pending bit
around an unbounded channel.

## Fix

Use one nonblocking slot per surface on both ports. Keep data in the VT and
coalesce only notifications. An optional Windows trace separates ingestion,
dispatch and the next render attempt.

## Verification and lesson

Exercise a stalled receiver with a burst of 10,000 signals, then signal again
during refresh and after teardown. Measure queue bounds independently of frame
rate. A bounded queue alone does not establish a visible speedup.
