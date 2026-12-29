"""Compare four alternating, isolated Windows quiet-write runs."""

import argparse
import json
from pathlib import Path
from statistics import median

from visible_frames import percentiles


def compare(reports):
    if len(reports) != 4:
        raise ValueError("Provide four runs in A B B A order")
    first = reports[0]
    if len({r["pid"] for r in reports}) != 4:
        raise ValueError("Expected four independent processes")
    groups = {"A": [], "B": []}
    medians = {"A": [], "B": []}
    for key, report in zip("ABBA", reports):
        if report["size"] != first["size"] or report["dpi"] != first["dpi"]:
            raise ValueError("Terminal dimensions or DPI changed")
        ms = report["write_to_pixel_ms"]
        if len(ms) != 14 or any(
            type(t) not in (int, float) or not 0 < t <= 2000 for t in ms
        ):
            raise ValueError("Expected fourteen complete marker observations")
        medians[key].append(round(median(ms), 3))
        groups[key].extend(ms)
    return {
        k: {
            "run_medians_ms": medians[k],
            "p95_ms": percentiles(v)["p95"],
            "observations": len(v),
            "over_100ms": sum(t > 100 for t in v),
        }
        for k, v in groups.items()
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", nargs=4, type=Path)
    paths = parser.parse_args().reports
    print(
        json.dumps(
            compare([json.loads(p.read_text(encoding="utf-8")) for p in paths]),
            indent=2,
        )
    )
