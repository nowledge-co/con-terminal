# Mobile terminal transport experiment

Run `node checkpoint.mjs /path/to/ghostty-vt-1.0.2-small.wasm` with the
verified official release asset. The local WASM asset passed the
upstream release manifest's SHA-256 check. The test uses real libghostty-vt
instances and synthetic terminal bytes. An optional second path argument
loads the binary checkpoint emitted by native-checkpoint.c, linked against
the official macOS XCFramework, before replaying output in WASM. It does not start a shell or open a
network socket.

## Terminal state and transport

- Bind a stream to a stable surface identity and host epoch after validating
  the paired device grant. Negotiate the snapshot format separately from the
  transport and libghostty ABI. Pin compatible host and client versions.
- Take a bounded snapshot from the authoritative terminal and assign its
  watermark at the exact same PTY state boundary. Send subsequent VT output
  bytes in order. Size and other host-side terminal state changes share the
  ordering. Only the desktop terminal responds to terminal protocol queries.
- Prototype framing is a 16-byte header plus an opaque binary payload.
  Sequence numbers deduplicate received frames. A gap pauses application of
  VT bytes until a new checkpoint. A new host epoch always needs a checkpoint.
  Cap frame bytes, queued bytes, snapshot continuation and decoded resources.
  For a slow reader, discard the stale queue at a checkpoint boundary.
- Keep session metadata and large attachment uploads separate from the VT feed.
  The input owner sends committed text, distinct control keys, and semantic
  paste events. Use input IDs and acknowledgments to prevent duplicate Enter
  and attachments. A lost acknowledgment after a host restart remains
  ambiguous and requires user review before retrying.

## Rendering

Use a single browser Canvas terminal surface backed by WASM render state.
Consume native cell spans, colors, grapheme clusters, cursor and Kitty
placements, with the terminal's font and palette. Batch arriving bytes and
paint on the browser frame clock. Reuse a render-state object and repaint
dirty rows, including the previous and current cursor rows. Shaping, font
fallback, pixel rounding, selection, IME and GPU acceleration are renderer
work. Verify on mobile before choosing Canvas 2D, a glyph atlas, or a native
canvas. The Canvas adapter now paints Ghostty's dirty rows using bulk cell reads,
per-cell colors, wide glyph positions, cursor and grapheme data. Run
`node crates/con-remote/web/canvas-terminal.test.mjs /path/to/ghostty-vt-1.0.2-small.wasm /path/to/native-checkpoint.bin`
to verify native checkpoint rendering, individual dirty rows and same-size
resync. Device rendering and font fallback still need mobile validation.

Device layout changes must keep the surface and its stream identity. Viewing
uses the existing desktop grid. A deliberate takeover can negotiate a new
size once the posture and keyboard settle. Put controls outside an occluding
hinge. Images uploaded from the phone are separate from rendering images
received through Kitty.

## Host implementation in progress

The shared Rust journal in con-terminal encodes the record format used by this
experiment. The portable Ghostty adapter samples that journal and the actual
terminal checkpoint under one lock, and records output and resize events only
while sharing is active. Theme changes and out-of-band terminal mutations
invalidate replay. The initial bound is 4 MiB per snapshot. Large scrollback
requires a visible-first checkpoint path before production rollout.

con-remote issues single-use pairing credentials, binds devices to the
verified external identity, and checks view and control grants per action.
The Cloudflare assertion verifier checks the signature, issuer, audience and
lifetime against a trusted key set. The loopback origin exchanges pairing
codes for secure cookies and streams records from registered sources.
The Fetch adapter reconstructs records across arbitrary HTTP chunk
boundaries and reconnects with the last applied epoch and sequence.
The host still needs to wire the workspace and refresh Access keys.

## Integration boundary

Windows/Linux already use the libghostty-vt terminal object. macOS uses
libghostty's embedded surface API and the currently pinned public header
exposes text reads, with no snapshot/output tap at the surface boundary.
Verify an upstream API for snapshot and output at the same watermark before
adding a production bridge. A parallel emulator fed an arbitrary suffix of
PTY output cannot safely attach to existing TUIs. Keep unauthenticated test
fixtures loopback-only and use no desktop control socket as a network API.

References

- https://lib.ghostty.org/vt/installing.html
- https://github.com/ghostty-org/ghostty/blob/vt-1.0.2/include/ghostty/vt/snapshot.h
- https://github.com/wey-gu/ghostty/blob/6e4acbf8edf9a66fe4e48680593a18ed14ba8e7f/include/ghostty.h
