# Windows terminal surface experiment

The direct path uses [the GPUI scene prototype](https://github.com/wey-gu/zed/commit/ba843df867dea1927158f9e36354277a7c1aecfc).
The macOS and Apple implementations retain their existing pins. Windows Beta builds
try direct transfer on opaque frames. Stable and unbranded builds retain
strips by default. The channel comes from the build, not the shell.

[Windows frame transfer](../settings.md#windows-terminal-rendering) selects
the process policy from the startup config. The file value `auto` follows the
channel. An explicit `CON_EXPERIMENTAL_D3D11` takes precedence and retains
its original diagnostic semantics:

- `0` or `compatibility` keeps strips. Unknown values also select strips.
- `auto` tries direct transfer when the destination device is available.
- `1` or `direct` preserves the original opt-in with the same safety checks as Auto.

Each failed export, import or paint requires a complete strip baseline and
a one-second cooldown. After three failures in a single view without an
accepted GPU paint, the process stops attempting direct transfer until
restart. Other panes return to strips on their next render. A strip frame
does not reset the failure count. A rejected paint takes precedence over a
later scene replay before the next prepaint. Check the log for the last
failing stage. No screen content is logged.

## 1.0 default decision

Keep strips as the default for Stable. The [release measurements](#release-profile-verification-2026-12-30)
show a substantial improvement on one adapter for a write-to-visible-pixel
workload. They do not establish key-to-display latency, sustained power use or
driver recovery across adapters. A failed or unavailable experiment should
leave the supported renderer usable.

Track broader enablement separately in #667. Before changing Stable,
compare sustained scrolling, input, memory and power on the same builds and
power settings. Exercise mixed DPI, adapter moves, sleep, occlusion and device
loss. Confirm the last frame returns without requiring a fresh PTY write.
Revisit the [fork maintenance and rollback requirements](../design/native-terminal-presentation.md#windows-opt-in-d3d11-handoff)
at every GPUI upgrade.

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
per measured phase at 60 Hz after warmup. That historical build used CON_BENCH_QPC=1,
CON_GHOSTTY_PROFILE=1 and con::perf logging to align win_render_frame
with QPC phase intervals. The benchmark-only QPC formatter has since been removed. Writer p95 was 17.05–17.13 ms.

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

## Destination-device recovery, 2026-12-30

This branch now includes the shipping quiet-frame drain from #702. A
transfer drops the imported texture, retained scene snapshot and the old
window's rejection signal. Require a full strip baseline before retrying.
Failed leases and rejected paints also back off for one second, then retry
on demand. The launch opt-in remains immutable. Moving an idle terminal
does not require a new PTY write to invalidate the old exported frame.

On the AMD Windows host, the linked hardware probe switched between two
independent destination devices on one adapter with unchanged VT contents.
Both snapshots matched full CPU readbacks. Each rejected the other device
and remained readable on its original device. The retry test covers both
orders of repaint and cooldown. The 100-frame submission loop completed
with a 1.121 ms median and 1.384 ms p95 in an unoptimized test build.
These numbers exclude display time. This exercises device replacement,
not forced driver removal, a cross-adapter copy or physical monitor changes.

Use the four-run quiet marker procedure in scripts/terminal/README.md.
Do not compare the previous experimental binary's strip results with
this build. The older binary predates #702 and its quiet-write stall
would inflate any estimated benefit.

Same-executable quiet writes on the visible AMD desktop at 144 DPI,
121 × 34 cells, in direct / strips / strips / direct order. Each process
discarded ten warm-ups and retained fourteen markers. The development
executable used a 32 MiB stack reserve for both modes after a debug startup
stack overflow. Performance logging was enabled for both.

| Path | Run medians (ms) | Pooled p95 (ms) | Over 100 ms |
| --- | --- | --- | --- |
| Direct | 27.301, 31.891 | 50.804 | 0/28 |
| Strips | 78.605, 77.271 | 91.490 | 0/28 |

The direct runs logged 40 and 34 surface outcomes plus two rendered
baselines each. Both controls logged 26 rendered outcomes and no surfaces.
Counts include startup and retries. This measures write to observed desktop
pixel on one machine. Repeat with an optimized build and monitor transitions
before considering a default change. Keystroke latency and physical scanout
remain unmeasured.

## Release-profile verification, 2026-12-30

One optimized executable on AMD Radeon Graphics, 144 DPI, 121 × 34 cells.
The process flag was the only launch difference. Run the quiet fixture in
direct / strips / strips / direct order, then reverse the order. Each
independent process dropped ten warm-ups and kept fourteen observations.
All four direct logs included surface frames (42, 42, 40, 43), and none
of the controls did. The test build compiled concurrently on this host.

| Path | Run medians (ms) | Overall median (ms) | Nearest-rank p95 (ms) | Over 100 ms |
| --- | --- | ---: | ---: | ---: |
| Direct | 30.011, 28.587, 31.557, 28.320 | 29.494 | 37.605 | 0/56 |
| Strips | 74.667, 72.671, 72.094, 73.364 | 73.159 | 89.048 | 1/56 |

This measures a PTY writer to a changed desktop pixel for isolated writes.
It excludes keystroke dispatch and physical display latency. Keep Stable on
strips until hardware coverage extends beyond this adapter,
including device removal, mixed DPI moves, sustained power and memory.

## Visible repeat and active cost, 31 December 2026

Same AMD Radeon Graphics, driver 32.0.21037.3009, 60 Hz, 144 DPI and
121 × 34 cells. The retained optimized binary (SHA-256
`ef882e25ee9bfa61bb4a3fb227d38a5f6b9649fa6e6f20e484cfcee0a94d0f19`)
predates Beta Auto. The only path selector was the process override.
Both ABBA and BAAB were measured. The local renderer check in #754
confirmed exclusive paths for all eight measured intervals. A setup attempt
that ran compatibility instead of direct was discarded before both batches.

| Path | Median write to pixel | Nearest-rank p95 | Slowest | Observations |
| --- | ---: | ---: | ---: | ---: |
| Direct | 32.120 ms | 38.842 ms | 54.070 ms | 56 |
| Strips | 76.163 ms | 88.156 ms | 89.359 ms | 56 |

A separate ABBA pass used three phases of 240 writes at 60 Hz after
one second of warmup each. Values are the two run results, not pooled.
Each phase used 15–16 process samples. See the
[resource sampler](../../scripts/terminal/README.md#windows-active-cpu-and-working-set).

| Workload | Direct CPU (% of one core) | Strips CPU | Direct median working set (MiB) | Strips median working set (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Sparse | 24.0 / 25.1 | 28.7 / 31.4 | 256.1 / 262.7 | 288.6 / 296.6 |
| Scroll | 28.3 / 30.7 | 35.3 / 36.7 | 256.4 / 263.0 | 288.7 / 296.8 |
| Redraw | 32.0 / 28.8 | 32.7 / 36.0 | 256.5 / 263.1 | 288.9 / 297.0 |

The active runs logged 858 and 860 surface outcomes, plus a few strip
frames whose timing was not isolated. These are
renderer outcomes, not displayed frame counts. Short runs cannot settle
battery usage, GPU residency, long-session growth or adapter switching.
