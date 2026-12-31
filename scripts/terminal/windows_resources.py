"""Attribute a Windows process sample to visible-frame fixture phases."""

import argparse
import csv
import json
import math
from pathlib import Path
from statistics import median


def summarize(report, rows):
    frequency = report["frequency"]
    if not isinstance(frequency, int) or frequency <= 0:
        raise ValueError("Invalid QPC frequency")
    samples = []
    for row in rows:
        if int(row["pid"]) != report["pid"]:
            raise ValueError("Unexpected process")
        ticks = int(row["qpc"])
        cpu = float(row["cpu_seconds"])
        memory = int(row["working_set_bytes"])
        if not math.isfinite(cpu) or cpu < 0 or memory <= 0:
            raise ValueError("Invalid process counters")
        if samples and (ticks <= samples[-1][0] or cpu < samples[-1][1]):
            raise ValueError("Process counters went backwards")
        samples.append((ticks, cpu, memory))

    result = {}
    for phase in report["phases"]:
        start, end = phase["start"], phase["end"]
        points = [s for s in samples if start <= s[0] < end]
        if len(points) < 3:
            raise ValueError("Too few process samples")
        first, last = points[0], points[-1]
        elapsed = last[0] - first[0]
        if elapsed < (end - start) * 0.75 or any(
            b[0] - a[0] > frequency for a, b in zip(points, points[1:])
        ):
            raise ValueError("Incomplete process capture")
        result[phase["mode"]] = {
            "samples": len(points),
            "cpu_percent_one_core": round(
                (last[1] - first[1]) * frequency * 100 / elapsed, 1
            ),
            "median_working_set_mib": round(median(p[2] for p in points) / 2**20, 1),
        }
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("samples", type=Path)
    args = parser.parse_args()
    report = json.loads(args.report.read_text(encoding="utf-8"))
    with args.samples.open(encoding="utf-8-sig", newline="") as stream:
        print(json.dumps(summarize(report, csv.DictReader(stream)), indent=2))
