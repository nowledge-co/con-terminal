# A rejected Windows surface could disable GPU imports indefinitely

The opt-in renderer used one shared flag both for the launch preference
and for a failed paint. A stale scene could flip it for the remainder of
the view's lifetime. Moving the view also retained a snapshot and a cache
of imports belonging to the previous window.

The launch preference is now immutable. On transfer, discard window-local
GPU state and detach the old scene's rejection signal. Require a complete
strip frame to reset the exporter's generation check. Transient rejection
also imposes a one-second cooldown. A later normal render can retry without
polling or adding a wakeup for idle terminals.

Test both the fallback and the next successful import without advancing
the VT generation. Compare pixels after changing destination devices.
A second D3D device on the same adapter is not a physical adapter reset.
Keep the production path unchanged pending independent display checks.

A separate failure occurs when the consumer never releases key 0.
In that case the producer cannot even reach the import callback. Report
a missing handle to the same retry policy and force full readback on
every failed handoff, including failures after a partial strip frame.
The linked probe deliberately leaves a lease unclaimed, checks immediate
CPU recovery and compares the recovered pixels with a fresh GPU import
without another terminal write.
