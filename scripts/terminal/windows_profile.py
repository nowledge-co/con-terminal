"""Summarize recent con::perf events locally without printing source lines."""

import argparse
from collections import Counter, defaultdict, deque
import json
from pathlib import Path
import re

from visible_frames import percentiles

TIMINGS = {
    "conpty_output": ("ingest_ms",),
    "win_output_wake": ("queue_ms",),
    "win_render_start": ("dispatch_ms",),
    "conpty_read": ("since_prev_ms",),
    "win_render_frame": ("snapshot_ms", "render_ms", "total_ms"),
    "win_renderer": ("draw_ms", "submit_ms", "drain_ms", "block_drain_ms", "total_ms"),
    "win_sync_render": ("session_ms", "image_ms", "total_ms"),
}
EVENT = re.compile(r"^\[[^\]]*\bINFO\s+con::perf\]\s+(\w+)\s+(.+)$")
MILLIS = re.compile(r"[0-9]{1,9}(?:\.[0-9]{1,6})?")
SOURCES = {
    "blocked_latest", "drained_during_submit", "drained_oldest",
    "fresh_submitted_waiting", "waiting_in_flight", "unchanged",
}


def summarize(lines, limit=2000):
    recent = deque(maxlen=limit)
    count = 0
    for line in lines:
        match = EVENT.match(line)
        if not match or match[1] not in TIMINGS:
            continue
        stage = match[1]
        fields = dict(token.split("=", 1) for token in match[2].split() if "=" in token)
        times = {
            key: float(fields[key]) for key in TIMINGS[stage]
            if MILLIS.fullmatch(fields.get(key, ""))
        }
        if not times:
            continue
        outcome = fields.get("outcome")
        source = fields.get("source")
        recent.append((
            stage, times,
            outcome if outcome in ("rendered", "pending", "unchanged")
            or (stage == "win_render_frame" and outcome == "surface") else None,
            source if source in SOURCES else None,
            fields.get("backlog") == "true",
        ))
        count += 1

    if not recent:
        raise ValueError("No usable con::perf events. Check the profiling settings.")
    timings = defaultdict(list)
    events = Counter()
    outcomes = defaultdict(Counter)
    sources = Counter()
    backlog = 0
    reads_since_image = 0
    for stage, times, outcome, source, queued in recent:
        events[stage] += 1
        for key, value in times.items():
            timings[f"{stage}.{key}"].append(value)
        if outcome:
            outcomes[stage][outcome] += 1
        if stage == "win_renderer":
            backlog += queued
            if source:
                sources[source] += 1
        if stage == "conpty_read":
            reads_since_image += 1
        elif ((stage == "win_sync_render" and outcome == "rendered")
              or (stage == "win_render_frame" and outcome == "surface")):
            reads_since_image = 0
    return {
        "truncated": count > len(recent),
        "events": events,
        "outcomes": outcomes,
        "renderer_sources": sources,
        "renderer_backlog_events": backlog,
        "trailing_reads_without_image": reads_since_image,
        "timings_ms": {key: percentiles(values) for key, values in timings.items()},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    try:
        with args.log.open(encoding="utf-8-sig", errors="replace") as stream:
            result = summarize(stream)
    except OSError:
        parser.error("Cannot open the profile log.")
    except ValueError as error:
        parser.error(str(error))
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
