"""Summarize a single-window PresentMon 2.6.1 QPC capture by PTY workload."""

import argparse
import csv
import json
import math
from pathlib import Path


def percentiles(values):
    valid = sorted(float(v) for v in values if v not in ("", "NA"))
    if any(not math.isfinite(v) or v < 0 for v in valid):
        raise ValueError("Invalid timing")
    result = {"n": len(valid)}
    if valid:
        for p in (50, 95, 99):
            result[f"p{p}"] = round(valid[math.ceil(len(valid) * p / 100) - 1], 3)
    return result


def interval_gaps(sample, refresh_hz):
    # Only compare measurements on the same PresentMon event. The fixture
    # write frequency is independent of display refresh.
    threshold = 1500 / refresh_hz
    paired = [
        (float(row["MsBetweenPresents"]), float(row["MsBetweenDisplayChange"]))
        for row in sample
        if all(row[key] not in ("", "NA") for key in
               ("MsBetweenPresents", "MsBetweenDisplayChange"))
    ]
    if not paired:
        raise ValueError("No paired present and display intervals")
    return {
        "threshold_ms": round(threshold, 3),
        "paired": len(paired),
        "long_present": sum(p >= threshold for p, _ in paired),
        "long_display": sum(d >= threshold for _, d in paired),
        "both": sum(p >= threshold and d >= threshold for p, d in paired),
    }


def summarize(report, rows, refresh_hz=None):
    if refresh_hz is not None and not 1 <= refresh_hz <= 1000:
        raise ValueError("Invalid display refresh rate")
    rows = [row for row in rows if int(row["ProcessID"]) == report["pid"]]
    if len({row["SwapChainAddress"] for row in rows}) != 1:
        raise ValueError("Expected a single swap chain for this PID")
    times = [int(row["TimeInQPC"]) for row in rows]
    results = {}
    for phase in report["phases"]:
        start, end = phase["start"], phase["end"]
        if not min(times) <= start < end <= max(times):
            raise ValueError("PresentMon capture must span the complete workload")
        sample = [r for t, r in zip(times, rows) if start <= t < end]
        seconds = (end - start) / report["frequency"]
        result = {
            "presents": len(sample),
            "writes_per_second": round(phase["writes"] / seconds, 2),
        }
        if "writes_qpc" in phase:
            ticks = phase["writes_qpc"]
            if (len(ticks) != phase["writes"] or len(ticks) < 2
                    or not start <= ticks[0] <= ticks[-1] < end):
                raise ValueError("Invalid PTY write timestamps")
            intervals = [(b - a) * 1000 / report["frequency"]
                         for a, b in zip(ticks, ticks[1:])]
            result["MsBetweenWrites"] = percentiles(intervals)
            if refresh_hz is not None:
                result["long_write_intervals"] = sum(
                    ms >= 1500 / refresh_hz for ms in intervals
                )
        for key in ("MsBetweenDisplayChange", "MsUntilDisplayed", "MsGPUBusy"):
            result[key] = percentiles(row[key] for row in sample)
        if refresh_hz is not None:
            for key in ("MsBetweenPresents", "MsInPresentAPI", "MsRenderPresentLatency"):
                result[key] = percentiles(row[key] for row in sample)
            result["gaps"] = interval_gaps(sample, refresh_hz)
        if not result["MsUntilDisplayed"]["n"]:
            raise ValueError("No displayed frames observed")
        results[phase["mode"]] = result
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("csv", type=Path)
    parser.add_argument("--refresh-hz", type=float, help="fixed display refresh rate for gap analysis")
    args = parser.parse_args()
    report = json.loads(args.report.read_text(encoding="utf-8"))
    with args.csv.open(encoding="utf-8-sig", newline="") as stream:
        print(json.dumps(summarize(report, csv.DictReader(stream), args.refresh_hz), indent=2))


if __name__ == "__main__":
    main()
