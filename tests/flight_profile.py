#!/usr/bin/env python3
"""Summarize a hubble-hd --trace CSV. All timings are from the saver."""

import argparse
import csv
import math
from pathlib import Path


def read_trace(source):
    rows = []
    for row in csv.DictReader(source):
        current = {key: int(value) for key, value in row.items()}
        if current["ticks"] != len(rows) + 1:
            raise ValueError("missing or duplicate tick")
        if rows:
            for key in current:
                if key not in ("width", "height") and current[key] < rows[-1][key]:
                    raise ValueError(f"{key} decreased at tick {current['ticks']}")
        rows.append(current)
    if len(rows) < 2:
        raise ValueError("need at least two ticks")
    return rows


def poses(rows, start=0, end=math.inf):
    """Simulation times of new composites in a wall-clock interval, in microseconds."""
    return [
        r["pose_us"] for i, r in enumerate(rows)
        if start * 1e6 <= r["elapsed_us"] < end * 1e6 and r["skies"] > (rows[i-1]["skies"] if i else 0)
    ]


def scheduled_ticks(samples, fps, speed, *, from_start=True):
    """Check the unpaced Filtered clock. Missing whole ticks are allowed."""
    if not (1 <= fps <= 60 and int(fps) == fps and 0.05 <= speed <= 4):
        raise ValueError("expected integer fps in 1..60 and speed in 0.05..4")
    if from_start and (not samples or samples[0] != 0):
        raise ValueError("expected the first camera pose at zero")
    # Clock rounds the period to nanoseconds once, then the trace rounds
    # each scaled time to microseconds. At 60 Hz this matters by tick 500.
    step = round(1e9 / fps) * speed / 1000
    slots = []
    for t in samples:
        slot = round(t / step)
        if abs(t - slot * step) > 0.501:
            raise ValueError(f"camera pose {t} us is between scheduled ticks")
        if slots and slot <= slots[-1]:
            raise ValueError(f"camera pose {t} us did not advance to a new tick")
        slots.append(slot)
    return slots


def summarize(rows, start=0, end=math.inf, *, check_poses=None):
    ticks = [r for r in rows if start * 1e6 <= r["elapsed_us"] < end * 1e6]
    if len(ticks) < 2:
        raise ValueError("need at least two ticks in the interval")
    first, last = ticks[0], ticks[-1]

    def delta(key):
        return last[key] - first[key]

    elapsed = delta("elapsed_us")
    if not elapsed:
        raise ValueError("zero-length interval")
    # Only a changed batch can refresh the view. The last tick can be an
    # interrupted upload, which still contributes bytes and CPU time.
    times = [
        r["elapsed_us"] for i, r in enumerate(rows)
        if start * 1e6 <= r["elapsed_us"] < end * 1e6 and r["batches"] > (rows[i-1]["batches"] if i else 0)
    ]
    gaps = sorted((b - a) / 1000 for a, b in zip(times, times[1:]))
    result = dict(
        elapsed_s=elapsed / 1e6,
        updates_s=delta("batches") * 1e6 / elapsed,
        spirals_s=delta("spirals") * 1e6 / elapsed,
        upload_MB_s=delta("upload_bytes") / elapsed,
        p95_ms=gaps[math.ceil(.95 * len(gaps)) - 1] if gaps else None,
        worst_ms=gaps[-1] if gaps else None,
    )
    if "shared_bytes" in first:
        result["shared_MB_s"] = delta("shared_bytes") / elapsed
    if "paint_waits" in first:
        result["paint_waits"] = delta("paint_waits")
        result["paint_arrivals"] = delta("paint_arrivals")
    if "rate_changes" in first:
        result["rate_changes"] = delta("rate_changes")
        result["skipped_ticks"] = delta("skipped_ticks")
    if "pose_us" in first and rows[-1]["pose_us"] > 0:
        samples = poses(rows, start, end)
        steps = [(b - a) / 1000 for a, b in zip(samples, samples[1:])]
        result["pose_first_ms"] = steps[0] if steps else None
        result["pose_min_ms"] = min(steps, default=None)
        result["pose_max_ms"] = max(steps, default=None)
        if check_poses is not None:
            fps, speed = check_poses
            slots = scheduled_ticks(samples, fps, speed, from_start=start == 0 and end == math.inf)
            result["pose_steps"] = len(steps)
            result["pose_multi_tick_steps"] = sum(b - a > 1 for a, b in zip(slots, slots[1:]))
            result["sender_gt25"] = sum(g > 25 for g in gaps)
            result["sender_gt_two_periods"] = sum(g * fps > 2000 for g in gaps)
    elif check_poses is not None:
        raise ValueError("need an unpaced Filtered trace with advancing pose_us")
    for stage in ("process", "paint", "encode", "write"):
        result[stage + "_cpu_pct"] = 100 * delta(stage + "_cpu_us") / elapsed
    for stage in ("paint", "encode", "write"):
        result[stage + "_ms"] = delta(stage + "_us") / 1000
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--window", action="append", nargs=2, type=float, metavar=("START", "END"),
                        help="also summarize ticks between these seconds (repeatable)")
    parser.add_argument("--check-poses", nargs=2, type=float, metavar=("FPS", "SPEED"),
                        help="check unpaced Filtered camera times and count multi-tick steps and sender gaps")
    args = parser.parse_args()

    def cell(name, value):
        if value is None:
            return ""
        if args.check_poses:
            if isinstance(value, int):
                return str(value)
            if name.endswith("_ms"):
                return f"{value:.3f}"
        return f"{value:.2f}"

    try:
        with args.trace.open(newline="") as f:
            rows = read_trace(f)
        all_ticks = summarize(rows, check_poses=args.check_poses)
        print("interval," + ",".join(all_ticks))
        for start, end in [(0, math.inf)] + (args.window or []):
            if not 0 <= start < end:
                parser.error("expected 0 <= START < END")
            label = "recorded" if math.isinf(end) and not start else f"{start:g}-{end:g}s"
            values = all_ticks if label == "recorded" else summarize(rows, start, end, check_poses=args.check_poses)
            print(label + "," + ",".join(cell(k, v) for k, v in values.items()))
    except (OSError, csv.Error, KeyError, ValueError, TypeError) as error:
        parser.error(f"{args.trace}: {error}")


if __name__ == "__main__":
    main()
