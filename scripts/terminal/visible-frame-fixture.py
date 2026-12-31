"""Drive bounded workloads inside a disposable Windows con window."""
import argparse
import ctypes
from ctypes import wintypes
import json
import os
from pathlib import Path
import sys
import time


def frame(mode, index, columns, rows):
    # Leave the last column unused. Wrapping would turn sparse writes into scrolls.
    width = max(1, columns - 1)
    pattern = "abcdef0123456789"
    shift = index % len(pattern)
    line = f"{index:06} " + (pattern[shift:] + pattern[:shift]) * (width // 16 + 1)
    line = line[:width]
    if mode == "sparse":
        return f"\033[3;1H{line}\033[6;1H{line[::-1]}"
    if mode == "scroll":
        return f"\033[{rows};1H{line}\r\n"
    if mode == "redraw":
        return "".join(f"\033[{row};1H{line}" for row in range(1, rows + 1))
    raise ValueError(mode)


def clock():
    ticks = ctypes.c_longlong()
    if not ctypes.windll.kernel32.QueryPerformanceCounter(ctypes.byref(ticks)):
        raise ctypes.WinError()
    return ticks.value


def window(pid):
    user = ctypes.windll.user32
    user.WindowFromPoint.argtypes = [wintypes.POINT]
    user.WindowFromPoint.restype = wintypes.HWND
    handle = wintypes.HWND(
        user.WindowFromPoint(
            wintypes.POINT(user.GetSystemMetrics(0) // 2, user.GetSystemMetrics(1) // 2)
        )
    )
    current = wintypes.DWORD()
    user.GetWindowThreadProcessId(handle, ctypes.byref(current))
    if (
        current.value != pid
        or user.IsIconic(handle)
        or not user.IsWindowVisible(handle)
    ):
        raise RuntimeError("Keep the disposable con window visible at screen center")
    return user.GetDpiForWindow(handle)


def run(pid, frames, hz):
    size = os.get_terminal_size()
    if size.columns < 40 or size.lines < 10:
        raise ValueError("Terminal must be at least 40 x 10")
    dpi = window(pid)
    if not dpi:
        raise RuntimeError("Cannot read window DPI")
    frequency = ctypes.c_longlong()
    if not ctypes.windll.kernel32.QueryPerformanceFrequency(ctypes.byref(frequency)):
        raise ctypes.WinError()
    report = dict(
        pid=pid, size=list(size), dpi=dpi, hz=hz, frequency=frequency.value, phases=[]
    )
    for mode in ("sparse", "scroll", "redraw"):
        sys.stdout.write("\033[2J\033[H")
        writes_qpc = []
        start = time.perf_counter()
        warmup = hz
        for i in range(frames + warmup):
            delay = start + i / hz - time.perf_counter()
            if delay > 0:
                time.sleep(delay)
            if i == warmup:
                before = clock()
            if window(pid) != dpi or os.get_terminal_size() != size:
                raise RuntimeError("Window geometry changed during capture")
            output = frame(mode, i, *size)
            if i >= warmup:
                writes_qpc.append(clock())
            sys.stdout.write(output)
            sys.stdout.flush()
        # Include the final write's frame interval before switching workloads.
        time.sleep(max(0, start + (frames + warmup) / hz - time.perf_counter()))
        report["phases"].append(
            dict(mode=mode, start=before, end=clock(), writes=frames, writes_qpc=writes_qpc)
        )
    return report


def marker(index, size):
    # Alternating muted fills, no cursor blink or further output until observed.
    color = "119;73;90" if index % 2 else "62;108;90"
    line = " " * (size.columns - 1) + "\r\n"
    return f"\033[2;1H\033[48;2;{color}m" + line * (size.lines - 3) + "\033[0m"


def quiet_writes(pid, profile=None):
    user, gdi = ctypes.windll.user32, ctypes.windll.gdi32
    user.GetDC.restype = wintypes.HDC
    user.ReleaseDC.argtypes = [wintypes.HWND, wintypes.HDC]
    gdi.GetPixel.argtypes = [wintypes.HDC, ctypes.c_int, ctypes.c_int]
    gdi.GetPixel.restype = wintypes.DWORD
    x, y = user.GetSystemMetrics(0) // 2, user.GetSystemMetrics(1) // 2
    size, dpi = os.get_terminal_size(), window(pid)
    if size.columns < 40 or size.lines < 10 or not dpi:
        raise RuntimeError("Expected a visible terminal at least 40 × 10")
    frequency = ctypes.c_longlong()
    if not ctypes.windll.kernel32.QueryPerformanceFrequency(ctypes.byref(frequency)):
        raise ctypes.WinError()
    dc = user.GetDC(None)
    if not dc:
        raise ctypes.WinError()
    samples = []
    try:
        for i in range(24):
            if window(pid) != dpi or os.get_terminal_size() != size:
                raise RuntimeError("Window geometry changed during capture")
            if i == 10 and profile:
                start_offset = profile.stat().st_size
            data = marker(i, size)
            start = clock()
            sys.stdout.write(data)
            sys.stdout.flush()
            while True:
                window(pid)
                pixel = gdi.GetPixel(dc, x, y)
                elapsed = (clock() - start) * 1000 / frequency.value
                if pixel == 0xFFFFFFFF or elapsed > 2000:
                    raise RuntimeError("Marker not observed within two seconds")
                # COLORREF stores red in its least significant byte.
                delta = (pixel & 255) - ((pixel >> 8) & 255)
                if (delta if i % 2 else -delta) > 12:
                    break
                time.sleep(0.002)
            if i >= 10:
                samples.append(elapsed)
            if i == 23 and profile:
                end_offset = profile.stat().st_size
            time.sleep(0.142 + (i * 7 % 19) / 1000)
    finally:
        user.ReleaseDC(None, dc)
    result = dict(pid=pid, size=list(size), dpi=dpi, write_to_pixel_ms=samples)
    if profile:
        result["profile_bytes"] = [start_offset, end_offset]
    return result


def record_renderer(result, profile, expected):
    # Some frames finish logging just after the marker is visible. Only
    # consume the captured interval, never a later frame from teardown.
    from compare_quiet import capture_lines, renderer_evidence

    result["frame_counts"] = renderer_evidence(capture_lines(profile, result), expected)
    del result["profile_bytes"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pid", type=int, help="visible con-app.exe process ID")
    parser.add_argument("report", type=Path)
    parser.add_argument("--frames", type=int, default=300)
    parser.add_argument("--hz", type=int, default=60)
    parser.add_argument("--profile", type=Path, help="record log offsets around quiet markers")
    parser.add_argument("--quiet-writes", action="store_true",
                        help="wait for each marker at screen center instead of streaming")
    parser.add_argument("--verify-renderer", choices=("surface", "rendered"),
                        help="retain only verified frame counts instead of log offsets")
    args = parser.parse_args()
    if args.verify_renderer and not args.profile:
        parser.error("--verify-renderer requires --profile")
    if not 2 <= args.frames <= 3600 or not 1 <= args.hz <= 240:
        parser.error("expected 2..3600 writes at 1..240 Hz")
    if args.profile and not args.quiet_writes:
        parser.error("--profile requires --quiet-writes")
    if sys.platform != "win32" or not sys.stdout.isatty():
        parser.error("run inside a disposable con terminal on Windows")
    with args.report.open("x", encoding="utf-8") as output:
        try:
            sys.stdout.write("\033[?1049h\033[?25l")
            result = quiet_writes(args.pid, args.profile) if args.quiet_writes else run(args.pid, args.frames, args.hz)
            if args.verify_renderer:
                record_renderer(result, args.profile, args.verify_renderer)
            json.dump(result, output)
        finally:
            sys.stdout.write("\033[?25h\033[?1049l")
            sys.stdout.flush()


if __name__ == "__main__":
    main()
