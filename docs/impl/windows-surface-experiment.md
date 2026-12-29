# Windows terminal surface experiment

This branch alone pins [the GPUI scene prototype](https://github.com/wey-gu/zed/commit/ba843df867dea1927158f9e36354277a7c1aecfc).
The macOS and Apple implementations retain their existing pins. The Windows
application still defaults to the strip renderer. Set
`CON_EXPERIMENTAL_D3D11=1` for a test process only. Remove the variable
and start a new process to revert. This is not a release configuration.

## Ownership and fallback

The terminal and GPUI each own a D3D11 device and use different versions of
the Windows bindings. Only a borrowed DXGI handle crosses that boundary.
The renderer copies its opaque BGRA target into a size-matched keyed
texture under key 0. GPUI opens it under key 1, snapshots it on the
window device and releases key 0. Both acquires use a zero timeout. Only
S_OK grants ownership. Retained scenes keep the immutable private copy.

This removes CPU mapping and atlas upload for accepted frames, but still
uses two GPU copies and a snapshot allocation. Each view reuses an
import only while both its borrowed handle and destination device match.
The opened texture retains the shared allocation, never a keyed lease. Do not call it
zero-copy. Never wait for a lease on the event thread. Discard the shared
allocation on failure. The staging ring must rebuild a full CPU baseline
even when the VT generation did not change. A rejected paint schedules a
new frame because a refresh during GPUI paint would be ignored.

Transparent backgrounds keep the existing renderer. Re-evaluate eligibility
when a full-screen TUI changes the effective opacity. Drop the imported
resource when falling back to strips or moving between windows. Sampling a texture
from a different window device is forbidden. Keep the same logical bounds,
resize gaps and overlay order on both paths.

## Reproduction

On Windows with the normal build prerequisites and an accessible GPU:

```powershell
cargo wtest -p con --bin con-app gpu_probe -- --ignored --nocapture --test-threads=1
```

This uses a real VT, DirectWrite and independent D3D devices. It compares
raw BGRA snapshots against complete CPU readbacks, checks cached replay
after resize, simulates rejection and exercises consecutive writes.
Readback here is a test oracle only.

Before considering rollout, verify native HWND presentation with split
panes, fractional DPI, cross-monitor moves, modals, resize and device loss.
Compare sustained frame times, memory, fallback frequency and input latency
against the strip renderer under identical loads. Offscreen copies alone
cannot establish a frame-rate improvement. Retain the public API and
upstream replacement requirements in the native presentation guide.

## Windows hardware check, 2026-12-27

The linked app test used Ghostty VT 1.1.0 and two hardware devices.
Mixed CJK, combining text, emoji and ANSI frames matched the CPU baseline
byte for byte at odd dimensions. Old snapshots survived resize and replay.
Rejection and translucent input returned CPU frames. All 100 consecutive
1280×720 submissions succeeded. In an unoptimized test build, after ten
warmups, feed through submission took 1.90 ms median and 2.31 ms p95.
The final readback was outside the sample. This SSH session did not test
an interactive compositor or compare equivalent end-to-end workloads.

## Window composition check, 2026-12-27

Run the second ignored test from an interactive Windows account with
the platform capture feature enabled.

```powershell
cargo wtest -p con --features gpui_platform/test-support --bin con-app gpu_window_probe -- --ignored --nocapture --test-threads=1
```

On a Windows desktop at 150% scale, a hidden, unfocused GPUI HWND rendered
240 frames into two 320×180 regions with rounded corners and a foreground
quad. Pixel samples confirmed overlay order, texture coverage in both
regions and corner exclusion. The capture dimensions changed after the
mid-run resize. The test reads back every frame and does not measure
presentation latency or verify visible swap-chain delivery. It shares
one texture between regions. Independent PTYs, cross-monitor moves,
device loss and comparative frame timings remain separate rollout checks.

## Independent renderer check, 2026-12-28

The updated probe feeds two separate VT screens into independent D3D11
renderers. On AMD Radeon Graphics at 150% scale, the 240-frame run kept
the blue and green tiles distinct across renderer recreation at frames
80 and 160 and window resize at frame 120. The red foreground quad and
rounded corner tests passed. This exercises producer replacement while
the consumer remains alive. It does not simulate driver removal, an
adapter change or a real cross-display move. Keep the strip renderer
enabled in shipping builds until those checks and latency comparisons
pass on representative hardware.

## Visible workload, 2026-12-29

Same Windows release-profile executable, Radeon Graphics, 144 DPI, 60 Hz,
121×34 cells, 1704×995 target. The window was visible at screen center.
Alternate the process flag on/off/off/on. Use the #701 fixture, 300 writes
per measured phase at 60 Hz after warmup. Enable CON_BENCH_QPC=1 with
CON_GHOSTTY_PROFILE=1 and con::perf logging to align win_render_frame
with the half-open QPC phase intervals. Writer p95 was 17.05–17.13 ms.

| Workload | Completed strip frames | Accepted surfaces | Strip attempt p95 ms | Direct attempt p95 ms |
| --- | ---: | ---: | ---: | ---: |
| Sparse | 147 / 137 | 277 / 276 | 1.43 / 1.34 | 1.91 / 2.33 |
| Scroll | 151 / 147 | 299 / 300 | 2.82 / 2.75 | 3.33 / 3.85 |
| Redraw | 137 / 145 | 272 / 276 | 2.75 / 2.67 | 3.37 / 3.39 |

The strip distribution includes pending attempts. The direct path
produced a surface on every measured attempt. Process working sets at
phase ends were about 288 MiB for strips and 262 MiB for surfaces. This
excludes dedicated GPU allocations. CPU use overlapped on full redraw.
PresentMon gave no usable swap-chain events for these runs, so these
counts measure application output only. Do not infer displayed FPS or
input latency. Keep the experiment opt-in.
