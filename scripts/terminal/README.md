# Program status acceptance

These fixtures exercise the real terminal path. They need only Python 3 and
do not read configuration, credentials, or session history. Run them inside a
disposable Con window, not by piping their output into a log collector.

## Lifecycle

```sh
python3 scripts/terminal/program-status-fixture.py lifecycle --seconds 3 --alternate-screen
```

Watch the tab or sidebar marker through working, a blocked child under an idle
root, clearing that child, working again, done, and error. The error survives
an alternate-screen change and process exit. Click another pane and type there:
that must not acknowledge this surface's error. Return to the emitting pane and
press a key: the unseen error marker should clear. Merely focusing it is not
acknowledgement. Tool-driven raw PTY writes intentionally do not acknowledge it.

For tmux, enable `set -g allow-passthrough on` and add `--tmux`. Capability replies
have additional active-pane limitations; see [Program status](../../docs/program-status.md).

Repeat in light/dark themes, compact/expanded tabs, and UI font sizes 12, 16,
and 24. Check the hover details, not just the icon. Native linked tests cover
malformed reports, prompt/reset behavior, and bounded record retention; this
fixture complements those tests rather than replacing them.

## Sustained output

```sh
python3 scripts/terminal/program-status-fixture.py load --seconds 30 --rate 120 --mode baseline
python3 scripts/terminal/program-status-fixture.py load --seconds 30 --rate 120 --mode status
```

Both conditions emit the same visible lines and equal-length escape sequences.
The baseline uses the unrecognized OSC 7502 opcode instead of OSC 7501. Start
from cleared status in each condition; a baseline run does not erase records
left by earlier OSC 7501 reports. The status run clears its own record on exit.
Alternate the order across several runs to reduce warmup/order effects.

While output is active, type in another pane, scroll the emitting pane, and
resize the window. Confirm the latest progress appears and the final clear
removes the marker. Use a native profiler for frame/keypress latency, with the
same app build, window geometry, theme, font, display refresh rate and PTY load
in both conditions. Record those conditions with the results.

The final JSON reports **emitter timing only**. A rate of 120 reports/second does
not establish 120 rendered frames/second. Control-socket reply latency similarly
does not measure typing or painting. Do not turn either into a UI FPS claim.

## Reducer cost

```sh
cargo run --locked --release -p con-core --example program_status_bench
cargo test --locked -p con-core --example program_status_bench
python3 -m unittest discover -s scripts/terminal -p 'test_*.py'
```

The benchmark black-boxes inputs and observed state, verifies the final progress
and bounded storage, warms both workloads and alternates sample order. It compares
OSC 7501 reduction with the existing progress observation, not a no-work loop.
It excludes parsing, detail formatting, PTY I/O, UI layout and painting. Keep the
raw JSON and build profile when recording results; no timing threshold is a CI
correctness test.

## Windows visible frame capture

Use a disposable, single-window con process on an unlocked desktop. Keep it
unobscured at the center of the primary monitor and hold size, DPI, opacity,
refresh rate and power plan constant. Use a separate socket and private
session and history paths. An SSH shell alone has no interactive desktop.

1. Find the disposable con-app PID in Task Manager. In a separate shell with
   the required ETW permissions, start [PresentMon 2.6.1](https://github.com/GameTechDev/PresentMon/releases/tag/v2.6.1).
   Replace 1234 with the PID in **both** commands. Use fresh output paths.

   ```powershell
   .\PresentMon-2.6.1-x64.exe --process_id 1234 --session_name con-visible-1234 --no_track_input --no_console_stats --qpc_time --timed 40 --terminate_after_timed --output_file frames.csv
   ```

2. Within ten seconds run the following from the project root in the
   disposable con terminal. The fixture uses the alternate screen for 18
   seconds. Each workload warms up for one second, then writes 300 updates
   at 60 Hz. The reported rate counts PTY writes, including coalesced writes.

   ```powershell
   python scripts/terminal/visible-frame-fixture.py 1234 report.json
   ```

3. Once capture ends, give the analyzer both files from the same run.

   ```powershell
   python scripts/terminal/visible_frames.py report.json frames.csv
   ```

The fixture checks the process at screen center for each write. It cannot
prove that every pixel is visible. The analyzer groups presents by their
QPC timestamp between phase boundaries. It excludes unavailable values per
metric and reports sample counts and nearest-rank percentiles in milliseconds.
New reports also include QPC ticks immediately before each measured write.
`MsBetweenWrites` excludes the warmup and the final sleep. Compare it with
`MsBetweenPresents` to check whether the producer itself missed a deadline.
Older reports omit that distribution. A presentation may contain multiple
writes or none. Do not pair them by index or infer key-to-display latency.
The experimental Windows profile counts accepted GPU snapshots as
`win_render_frame` outcomes named `surface`. They bypass CPU strip assembly.
Acceptance does not prove an image reached the display. For interpretation see
[the Windows release baseline](../../docs/impl/portable-frame-budgets.md#windows-visible-window-baseline).

For a fixed-refresh display, add `--refresh-hz 60` to the analyzer command,
substituting the actual monitor rate. Leave it out for variable refresh.
The threshold is 1.5 display periods. `both` counts long application and
display intervals on the same present, excluding missing measurements.
The fixture's write rate does not determine the monitor refresh rate.

## Share a Windows rendering summary

For a short, isolated reproduction, launch a fresh con process from
PowerShell with profiling enabled. This example scopes the variables to
that child using PowerShell 7.4 or newer.

```powershell
$log = Join-Path $env:TEMP ("con-profile-" + [guid]::NewGuid() + ".log")
Start-Process "$env:LOCALAPPDATA\Programs\con-terminal\con-app.exe" -Environment @{
    CON_LOG_FILE = $log
    CON_GHOSTTY_PROFILE = '1'
    RUST_LOG = 'off,con::perf=info'
}
```

After reproducing the symptom, run this locally from the checkout.

```powershell
python scripts/terminal/windows_profile.py $log
```

Share the summary with the app version, last action and whether the Settings
window still responds. Keep the original log private. The script reads the
last 2,000 recognized events, prints only predefined categories, counts and
timing statistics, and makes no network requests. Profiling adds overhead.

Use a single active pane. The log does not identify which pane produced
each event. A trailing read without a new image can be normal for control
sequences or unchanged output. The read interval includes time waiting for
the child. Stage timings overlap and cannot be added to estimate latency.

Newer instrumented builds can also report three intervals before rendering.
Older logs omit them. Each distribution has its own sample count.

- `conpty_output.ingest_ms` covers transcript buffering and VT ingestion per chunk.
- `win_output_wake.queue_ms` covers the first outstanding signal until GPUI
  processes it. Several chunks can share that signal.
- `win_render_start.dispatch_ms` measures from the first processed wake until
  the next render attempt. A hidden or minimized view can delay that attempt.

These are not per-keystroke measurements. Use a visible pane for pacing tests.

## Last write before idle (Windows)

Center a disposable con window on the primary screen. In that terminal run
the following with the window's process ID and a new output path:

```powershell
python scripts/terminal/visible-frame-fixture.py 1234 idle.json --quiet-writes
```

This opt-in test alternates two muted fills. It samples one desktop pixel
at screen center while the specified process owns that point. It stores
only timings, PID, size and DPI. Keep the center over the terminal grid,
away from overlays. After ten warmup writes it records fourteen intervals
from immediately before writing to the first matching desktop color.
Each marker must appear within two seconds without a subsequent write.
The reader polls at roughly 2 ms plus capture cost. This is an observation
of the desktop compositor, not hardware scanout or keyboard latency.
Do not mix this report with streaming PresentMon captures.

For a paired comparison, launch four separate processes in A B B A order
with the same binary, terminal size, foreground visibility, power mode and
display. Change only the renderer flag. Check the renderer's profile for
each run so a fallback cannot masquerade as a direct frame. Then run:

```sh
python3 scripts/terminal/compare_quiet.py a1.json b1.json b2.json a2.json
```

For Windows Auto versus compatibility, use one fresh profiling log per
process. Add `--profile path/to/a1.log` to the quiet fixture command inside
each terminal, using that process’s log. Only the byte offsets around the
14 measured writes are added to the report. Keep original logs local.
Record A with Auto on an opaque pane and B with
`CON_EXPERIMENTAL_D3D11=0`. Reverse the roles with `--direct B` for the
second batch. Supply logs from the same processes in report order.

```sh
python3 scripts/terminal/compare_quiet.py a1.json b1.json b2.json a2.json \
  --direct A --profiles a1.log b1.log b2.log a2.log
```

To keep logs on the test device, add `--verify-renderer surface` (Auto)
or `--verify-renderer rendered` (compatibility) to each profiled fixture
command. This checks the measured interval before leaving the alternate
screen and saves counts in place of log offsets. Copy only the four JSON
reports. Verify the group order with
`python3 scripts/terminal/compare_quiet.py a1.json b1.json b2.json a2.json --direct A`.
A missing or mixed report fails the comparison. Keep timing-only runs separate.

The optional check requires at least 14 frame outcomes on the expected path.
Mixed frame paths inside the capture invalidate the run. Warmup and
exit from the alternate screen are outside the measured interval. Use one opaque, fixed-size
pane per process. Only counts are emitted. This catches mixed paths but
cannot associate individual log records with pixels or verify log ownership.

The report keeps both medians visible to expose ordering effects. P95 and
the count above 100 ms pool 28 observations per mode. The script checks
the PID, grid, DPI and marker samples. The operator must verify the flags
and build identity separately. Discard a batch on timeout or occlusion.
Do not extrapolate to continuous animation, GPU work or scanout latency.

## Static Kitty graphics

In a fresh pane at least 40 columns by 10 rows, run the fixture directly,
outside tmux or SSH. Use the host that draws the window.

```sh
python3 scripts/terminal/kitty_graphics.py --host linux-wayland --report graphics.json
```

On Windows, use `python` and `--host windows`. Other choices are `macos`,
`linux-x11`, `windows-wsl` (Windows con running a WSL shell) and `wslg`
(Linux con drawing through WSLg). Repeat on each display stack separately.

1. Expect a red/green split, a green crop and a translucent red block.
   Resize before answering. Check the crop and spacing again.
2. The right block turns blue. Check for stale or overlapping pixels.
3. The center clears. Both neighbors must remain visible.

Answer y, n or s to skip each check. Ctrl+C cancels. The probe uses the
alternate screen, deletes its own image IDs and returns to the original screen.
Exit status is 0 for all passes, 1 for a mismatch and 2 for an incomplete run.
Answers are human observations. For automated coverage see the
[renderer matrix](../../docs/impl/terminal-rendering.md#static-image-coverage).

Omit `--report` to leave no file. The optional report creates a new local file
containing the chosen host, row and column counts and answers. Nothing is
uploaded. Include the con build and display scale separately when reporting
a problem. No terminal transcript or machine identifiers are needed.

### Windows active CPU and working set

Start this sampler in a separate PowerShell before the visible fixture.
Use the same disposable con PID for both commands and a fresh file per run.
In the test window run the commands below the comment. Keep its grid visible.

```powershell
./scripts/terminal/sample-windows-process.ps1 -ProcessId 1234 -OutputPath process.csv

# In the test window
python scripts/terminal/visible-frame-fixture.py 1234 workload.json --frames 240 --hz 60
python scripts/terminal/windows_resources.py workload.json process.csv
```

The sampler reads only counters for the specified process every 250 ms.
It stops after 60 seconds or when the process exits. The analysis uses the
same QPC clock as the writer, discards warmup and requires samples spanning
at least 75% of each phase. CPU is a percentage of one logical processor
and may exceed 100%. Working set is resident process memory, not GPU memory.
These figures do not measure frame delivery. Check renderer outcomes separately.
