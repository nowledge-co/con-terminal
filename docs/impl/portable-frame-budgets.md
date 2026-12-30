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

## Windows visible window baseline

On 2026-12-28 we ran two independent copies of the [beta.250 Windows
release](https://github.com/nowledge-co/con-terminal/releases/tag/v0.1.0-beta.250)
in sequence. Both used the shipping strip renderer, AMD Radeon Graphics,
Balanced power plan, 1920×1200 at 60 Hz, 144 DPI and one visible 121×34
ConPTY. Each ran in its own process with disposable session and history
paths. [Reproduction and analysis](../../scripts/terminal/README.md#windows-visible-frame-capture)
use Python 3.12 and PresentMon 2.6.1. Both traces reported a single
Composed: Flip swap chain.

Each cell lists run 1 / run 2. Timings are milliseconds. Each workload
wrote 300 updates over five seconds after a one-second warmup.

| Workload | Displayed samples | Display interval p50 | Display interval p95 | Display interval p99 | Present to display p95 | GPU busy p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Two rows | 285 / 284 | 16.68 / 16.68 | 32.84 / 32.88 | 33.37 / 33.51 | 29.24 / 29.14 | 2.22 / 2.22 |
| Scroll | 299 / 300 | 16.66 / 16.65 | 17.14 / 17.11 | 17.62 / 17.33 | 28.94 / 28.91 | 3.30 / 3.11 |
| Full redraw | 294 / 284 | 16.65 / 16.66 | 17.31 / 33.04 | 33.18 / 33.42 | 28.93 / 28.95 | 3.21 / 3.42 |

We sampled con-app process CPU time and working set roughly every 250 ms.
CPU time divided by elapsed time (one full core = 100%) was 26.6 / 27.3%
for two rows, 27.6 / 34.5% for scroll and 31.4 / 29.3% for full redraw.
Median working sets ranged from 309.3 to 309.6 MiB. The final sampled
process high-water mark was 310.6 MiB in each run.

Sparse updates repeatedly took two refresh intervals at p95. Sustained
scrolling was steadier. GPU busy time alone cannot explain the difference.
Next, trace VT damage through invalidation and GPUI submission on sparse
updates. PresentMon observes display changes but cannot identify the write
that produced each frame. These numbers do not measure keyboard latency.

**Decision for #667:** retain strips in Stable. Compare both modes
in the same optimized [experimental build](https://github.com/nowledge-co/con-terminal/blob/7fdc6c17/docs/impl/windows-surface-experiment.md)
before considering a switch. Compare `CON_EXPERIMENTAL_D3D11=1` with
`CON_EXPERIMENTAL_D3D11=0` in separate processes, including in Beta. Require
confirmed texture acceptance, rejection counts and full-frame fallback
after device loss. Measure input latency, resizing, occlusion and
cross-adapter moves separately. The private GPUI import and scene code
would add device lifetime and snapshot compatibility maintenance. Retire
that code once an upstream compatible GPUI family provides the required
Windows texture ownership and clipping semantics alongside the existing
macOS synchronization contract.

### Where the long intervals begin

Reanalyzing the same beta.250 captures with `--refresh-hz 60` pairs each
display change with its application present. At the 25 ms threshold, every
long display interval also had a long interval between presents on that
same event. Counts were 15/16 for sparse updates, 1/0 for scroll and 7/16
for redraw. Sparse present intervals had p95 values of 26.53/29.45 ms.
The sparse GPU busy maxima were 3.24/2.91 ms and time inside Present
peaked at 2.00/2.08 ms.

Start investigation before submission, including producer jitter, ConPTY
batching, frame scheduling and strip preparation. This correlation cannot
separate those causes. In particular, these traces do not pair individual
writes with pixels. Use the [local profile summary](../../scripts/terminal/README.md#share-a-windows-rendering-summary)
to compare stage distributions before collecting a more invasive trace.

### Profiled beta.251 capture, 2026-12-29

One complete 121×34 capture on the same Windows host at 144 DPI and
60 Hz, Balanced power, with optional profiling enabled. We discarded
a separate trace that started after the sparse workload began. Values
are p95 milliseconds across the five measured seconds of each phase.

| Workload | Presents | Displayed samples | Present interval | Display interval | GPU busy |
| --- | ---: | ---: | ---: | ---: | ---: |
| Sparse | 284 | 244 | 29.04 | 33.61 | 2.39 |
| Scroll | 297 | 234 | 26.99 | 33.42 | 3.68 |
| Redraw | 282 | 237 | 28.77 | 33.48 | 3.62 |

Across the entire profile, including warmup, p95 was 0.028 ms for
1,806 VT ingests, 7.07 ms for 1,547 output wake queue waits, 15.09 ms
for 1,041 dispatch waits and 3.05 ms for 1,049 sync render attempts.
Logging adds overhead. These populations differ, so do not add their
percentiles. The dispatch tail merits investigation alongside readback.
An earlier unprofiled build is not a controlled comparison.

## Output wake budget

Both portable views use a single pending notification per surface. PTY bytes
are processed before the wake. The reader never waits for the UI to consume
a notification. Receiving it releases the slot before processing the refresh,
so output arriving during the refresh can schedule another one. Linux retains
its dirty check and Windows retains its renderer mailbox and render holds.

With Windows profiling enabled, compare these events in one visible pane:

| Event | Boundary |
| --- | --- |
| `conpty_output` | Transcript buffering and VT feed for one read |
| `win_output_wake` | First queued wake to GPUI dispatch |
| `win_render_start` | First such dispatch to the next sync attempt |

One render attempt may consume several wakes or produce no new image. A
hidden view may delay rendering indefinitely. Do not add these distributions
or interpret them as latency to visible pixels.

## Hidden surface work

A hidden terminal still consumes PTY output, advances the VT, maintains
synchronized-output timeouts and delivers effects. Only presentation can wait.
Linux leaves the dirty bit set and refreshes the snapshot on reveal, including
when the application has stopped writing. Windows keeps the existing D3D11
mailbox and suppresses hidden output invalidations. Focus alone is insufficient
because multiple panes can be visible at once.

A local Linux probe on WSL2 ran a real shell in a 120 × 24 PTY. For each of
500 iterations the shell rewrote one row and emitted a distinct OSC title.
After observing the title, the probe timed the deferred-work and drain calls
together and counted changes to the view snapshot generation. Each build ran
visible, hidden, hidden, visible. Linked VT 1.1.0 at e3cb632, unoptimized test
binary. The baseline used the Linux view from 1a6494af.

| Linux view | Hidden generation changes per run | Hidden pump total per run | Visible pump total per run |
| --- | --- | --- | --- |
| Before | 500, 500 | 100.47, 93.44 ms | 89.85, 93.26 ms |
| Deferred presentation | 0, 0 | 6.00, 6.61 ms | 105.24, 91.04 ms |

This probe isolates UI-thread work. It excludes time waiting for the PTY,
queued asynchronous callbacks, drawing and the compositor. Two visible runs
are insufficient to establish a change in visible performance. The automated
test checks final content and title delivery rather than enforcing a noisy
timing threshold.
