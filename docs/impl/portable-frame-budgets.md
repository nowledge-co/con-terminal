# Portable terminal frame budgets

A keypress crosses several queues. Measure the PTY, VT snapshot, renderer
and window presentation separately. A snapshot benchmark cannot establish
input-to-display latency. This separation follows the approach in
[Nex's measurements](https://github.com/huacnlee/nex/blob/a25a96fc0ac45b112dfb47d28723cacdcb1fc1c0/docs/performance.md).
con has no extra server-to-client hop for local terminal output.

## Reproduce

Use a real linked library. On Windows and Linux run these from the root.
For the CPU probe on macOS add `--features vt-tests` before the filter.

```sh
cargo test -p con-ghostty --lib portable_frame_latency -- --ignored --nocapture
# Windows only
cargo test -p con-ghostty --lib conpty_transport -- --ignored --nocapture
cargo test -p con-ghostty --lib rendered_frame_latency -- --ignored --nocapture
cargo test -p con-ghostty --lib composition_backbuffer -- --ignored --nocapture
cargo test -p con --no-default-features --features con/bin-con-app --bin con-app measure_patched_bytes -- --ignored --nocapture
```

Do not run every ignored test together. One is a child writer that emits
4 MiB. Keep compiler, VT revision, terminal geometry, CPU power state and
test profile constant across revisions. Repeat on an idle machine. Use
`CON_GHOSTTY_PROFILE=1` for the application's stage timings. Capture
presentation separately with a real desktop compositor.

- **VT** measures feed or resize through extraction and acknowledgement.
  The fixture warms up 20 frames and reports 300 nearest-rank samples for
  each workload and size. It exercises mixed CJK, combining characters,
  emoji, SGR colors, scrolling and two-row cursor-addressed updates.
- **ConPTY** starts only the fixture executable. A completion marker
  spans arbitrary read boundaries. Compare transport alone with the same
  stream fed into VT. Count source and delivered bytes separately because
  conhost rewrites output. This is a line-at-a-time writer.
- **Windows rendering** includes glyph drawing, staging and CPU image
  assembly. It checks alternating glyphs actually change the resulting
  pixels. GPUI upload and scanout follow this boundary.
- **Composition** checks a known pixel after copying to a DXGI composition
  buffer. A noninteractive session can return DXGI_ERROR_NOT_CURRENTLY_AVAILABLE.
  The probe explicitly reports when it verifies only an offscreen texture.
  This does not exercise on-screen composition.

## Cache contract

Each renderer owns a frame. Text readers keep independent snapshots.
Reuse requires the same screen identity, grid, alternate-screen state and
a continuous generation. A missed or acknowledged damage set requires a
full copy. Search colors come from the untinted grid. Shape a grapheme
within one Ghostty cell, including clusters exceeding the inline buffer.
Style IDs have page-local scope and are cached only within a row. Always
resolve palette and RGB background cells independently.

The Linux row cache checks the generation it actually painted. If several
frames coalesced, rebuild all rows. Otherwise include old and new block
cursor rows and VT damage. Preserve the last complete frame on contention.

Linux lays out the text grid as a single canvas. The shape cache and
selection invalidation remain row-local. Keep a row mask and a span mask
so wide ink cannot escape into adjacent cells. When Kitty needs a layer
under text, draw cell backgrounds in the separate pass exactly once.

Windows transfers a full readback allocation directly into an image.
On partial updates replace only intersecting 128-physical-pixel strips,
including fully transparent pixels. Reuse unaffected ranges of the base
texture with clipped quads. Never blend new glyphs over old text. Build
all replacements before publishing any. A geometry change requires a
fresh full readback.

The immutable base and its overrides may coexist until the last strip
changes or a full frame arrives. This can approach two frames of retained
pixels plus transient images waiting for the next prepaint. Evict replaced
atlas entries after paint. The staging ring and GPUI upload remain.

## Compatibility gates

The [pinned bridge](https://github.com/wey-gu/ghostty/commit/e3cb632d546a667ddfbb23d0f87484a6e13cc2df) is based on the official
[VT release](https://github.com/ghostty-org/ghostty/tree/58deb5fb92503433c9da25047f9e7932b0ef1a2c).
Replay only the four existing bridge commits for OSC 7501, OSC 7577,
ordered mobile capture/input and mailbox cleanup. Compare zero-context
diffs, verify the ABI manifest against the selected headers and run the
native checkpoint to WASM test. Keep the same revision for embedded,
VT and browser builds. Windows supports [opt-in functional key records](windows-port.md#optional-conpty-key-records).
Full physical keyboard fidelity still requires native scan codes.

The pinned GPUI Windows renderer owns its composition tree privately.
The reviewed gpui-pre 0.3.16 Window::paint_surface still requires Apple
platforms. gpui-component and gpui-base 1.1.0 resolve gpui 0.3.0, a
different package identity. The newer snapshot also lacks con's macOS
presentation synchronization hook. Keep the compatible package family
together. To remove the Windows readback, GPUI needs a scene primitive
with device lifetime, clip, opacity, occlusion and z-order semantics.
Require resize, device loss, split, overlay and modal tests before
selecting it. A separate child HWND would obscure GPUI overlays.

## Reference run, 2026-12-27

One Windows host and its Ubuntu WSL guest, optimized Cargo test profile,
same 1.1.0 library on both sides of each comparison. Values are
microseconds at 200×60. These are development samples, not CI thresholds.
Background scheduling and power state affect the tails.

| Host | Operation | Prior p50 | New p50 | New p95 | New p99 |
| --- | --- | ---: | ---: | ---: | ---: |
| Windows | One-row echo | 110.8 | 4.6 | 4.6 | 4.7 |
| Windows | Two-row TUI | 35.9 | 9.9 | 10.2 | 10.3 |
| Windows | Scroll | 499.1 | 267.0 | 277.2 | 329.0 |
| Windows | Resize | 598.9 | 390.5 | 418.1 | 510.5 |
| WSL | One-row echo | 40.7 | 4.5 | 4.6 | 4.6 |
| WSL | Two-row TUI | 30.4 | 9.6 | 9.9 | 21.6 |
| WSL | Scroll | 368.8 | 270.8 | 289.4 | 307.5 |
| WSL | Resize | 567.1 | 369.4 | 399.7 | 529.2 |

The 1280×720 Windows rendering probe measured 2.41 / 3.00 / 3.29 ms
through BGRA assembly. All 300 measured frames used partial readback.
The SSH service session allowed offscreen D3D copies only. ConPTY delivered
about 65,580 chunks for 65,536 line writes. Transport alone measured
2.63 MB/s of source data, and adding VT parsing measured 2.51 MB/s.
Do not extrapolate this to a writer with large buffered writes.

The separate Windows strip probe moves a 20-pixel-high patch by 29 rows
per sample, warms up for 20 frames and measures 300 replacements. At
1920×1080 it built 1,097,728 bytes per frame on average instead of
8,294,400. At 3840×2160 it built 2,228,224 instead of 33,177,600.
These are CPU image payload sizes. The probe excludes atlas allocation,
GPU transfer, presentation and full-screen redraws.

## Portable text input and drawing

For Windows IME positioning, read the last extracted frame and metrics
in renderer-then-frame order using nonblocking locks. Never extract a
fresh VT snapshot to answer an input method query. On both platforms
the only editable surrounding text is the active preedit. UTF-16 ranges
must not split a surrogate pair. AltGr and composition text belong to
the platform input handler, while navigation repeats use the VT encoder.

Linux caches glyph positions in logical pixels and resolves atlas tiles
at paint time. This avoids retaining device-specific coordinates across
DPI changes. Preserve GPUI decoration painting for underlines, strike and
multi-style runs. Test both paths with the same fractional row geometry.
