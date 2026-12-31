"""Compare four alternating, isolated Windows quiet-write runs."""

import argparse
import json
from pathlib import Path
from statistics import median

from visible_frames import percentiles
from windows_profile import EVENT, MILLIS


def capture_lines(path, report):
    offsets = report.get("profile_bytes")
    if not isinstance(offsets, list) or len(offsets) != 2 or any(type(n) is not int for n in offsets):
        raise ValueError("Capture again with --profile to record the marker interval")
    start, end = offsets
    if not 0 <= start < end <= path.stat().st_size or end - start > 16 * 1024 * 1024:
        raise ValueError("Invalid or truncated marker interval")
    with path.open("rb") as stream:
        stream.seek(start)
        data = stream.read(end - start)
    if len(data) != end - start:
        raise ValueError("Profile changed during analysis")
    return data.decode("utf-8-sig", errors="replace").splitlines()


def renderer_evidence(lines, expected):
    """Reject mixed paths within the measured interval."""
    if expected not in ("surface", "rendered"):
        raise ValueError("Unknown renderer")
    surfaces = strips = 0
    for line in lines:
        match = EVENT.match(line)
        if not match or match[1] != "win_render_frame":
            continue
        fields = dict(token.split("=", 1) for token in match[2].split() if "=" in token)
        if not MILLIS.fullmatch(fields.get("total_ms", "")):
            raise ValueError("Incomplete frame timing in profile")
        outcome = fields.get("outcome")
        if outcome == "surface":
            if expected != "surface":
                raise ValueError("Unexpected direct frame in compatibility run")
            surfaces += 1
        elif outcome == "rendered":
            if expected == "surface":
                raise ValueError("Unexpected strip during direct capture")
            strips += 1
        elif outcome not in ("pending", "unchanged"):
            raise ValueError("Unknown frame outcome in profile")
    if (surfaces if expected == "surface" else strips) < 14:
        raise ValueError("Insufficient frame evidence for 14 marker writes")
    return {"surface": surfaces, "rendered": strips}



def embedded_counts(report, expected):
    counts = report.get("frame_counts")
    if (
        not isinstance(counts, dict)
        or counts.keys() != {"surface", "rendered"}
        or any(type(n) is not int or n < 0 for n in counts.values())
        or counts[expected] < 14
        or sum(counts.values()) != counts[expected]
    ):
        raise ValueError("Missing, mixed or mismatched renderer evidence")
    return counts


def compare(reports, direct=None):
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
    summary = {
        k: {
            "run_medians_ms": medians[k],
            "p95_ms": percentiles(v)["p95"],
            "observations": len(v),
            "over_100ms": sum(t > 100 for t in v),
        }
        for k, v in groups.items()
    }

    if direct or any("frame_counts" in report for report in reports):
        if direct not in ("A", "B"):
            raise ValueError("Identify the direct group with --direct A or B")
        for group, report in zip("ABBA", reports):
            expected = "surface" if group == direct else "rendered"
            counts = embedded_counts(report, expected)
            summary[group].setdefault("frame_counts", []).append(counts)
    return summary


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", nargs=4, type=Path)
    parser.add_argument("--profiles", nargs=4, type=Path, help="fresh con logs in report order")
    parser.add_argument("--direct", choices=("A", "B"), help="which group tried direct transfer")
    args = parser.parse_args()
    if args.profiles and not args.direct:
        parser.error("Supply --profiles and --direct together")
    paths = args.reports
    reports = [json.loads(p.read_text(encoding="utf-8")) for p in paths]
    if args.profiles and any("frame_counts" in report for report in reports):
        parser.error("Do not mix inline evidence and separate logs")
    try:
        result = compare(reports, None if args.profiles else args.direct)
    except ValueError as error:
        parser.error(str(error))
    if args.profiles:
        if len({path.resolve() for path in args.profiles}) != 4:
            parser.error("Each process needs a separate profile")
        for group, path, report in zip("ABBA", args.profiles, reports):
            expected = "surface" if group == args.direct else "rendered"
            try:
                counts = renderer_evidence(capture_lines(path, report), expected)
            except OSError:
                parser.error("Cannot read profile")
            except ValueError as error:
                parser.error(f"Run {group}: {error}")
            result[group].setdefault("frame_counts", []).append(counts)
    print(json.dumps(result, indent=2))
