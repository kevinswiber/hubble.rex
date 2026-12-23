#!/usr/bin/env python3
"""Summarize a hubble-hd --trace CSV. All timings are from the saver."""

import argparse
import csv
import math
import sys
from pathlib import Path


def field_raster(width, height, scale):
    """The Rust field caps its even grid before rounding the scaled raster."""
    limit = min(1, math.sqrt(2_400_000 / (width * height)))
    grid = (2 * max(1, int(n * limit / 2)) for n in (width, height))
    return tuple(max(2, int(n * scale + 0.5)) for n in grid)


def check_worker_clock(row, previous):
    required = {"worker_misses", "worker_miss_us", "encoded_us", "skies", "wake_us", "elapsed_us"}
    if not required <= row.keys():
        raise ValueError("incomplete worker clock")
    old = previous or {"worker_misses": 0, "worker_miss_us": 0, "encoded_us": 0, "skies": 0}
    fresh = row["skies"] > old["skies"]
    if not 0 <= row["encoded_us"] <= row["elapsed_us"]:
        raise ValueError("encoding time outside the trace clock")
    if not fresh and row["encoded_us"] != old["encoded_us"]:
        raise ValueError("encoding time changed without a fresh image")
    missed = row["worker_misses"] - old["worker_misses"]
    if missed == 0 and row["worker_miss_us"] == old["worker_miss_us"]:
        return
    if missed != 1 or fresh or not row["wake_us"] <= row["worker_miss_us"] <= row["elapsed_us"]:
        raise ValueError("worker miss outside an empty tick")


def read_trace(source):
    rows = []
    for row in csv.DictReader(source):
        current = {key: int(value) for key, value in row.items()}
        if current["ticks"] != len(rows) + 1:
            raise ValueError("missing or duplicate tick")
        if "worker_miss_us" in current or "encoded_us" in current:
            check_worker_clock(current, rows[-1] if rows else None)
        if "crowd_fade" in current:
            fade = current["crowd_fade"]
            if not 0 <= fade <= 1000:
                raise ValueError("invalid crowd fade")
            if current["skies"] == (rows[-1]["skies"] if rows else 0):
                if fade != (rows[-1]["crowd_fade"] if rows else 0):
                    raise ValueError("crowd fade changed without a fresh image")
        if "png8_crc32" in current:
            crc = current["png8_crc32"]
            if not -1 <= crc < 2**32:
                raise ValueError("invalid PNG8 checksum")
            if current["skies"] == (rows[-1]["skies"] if rows else 0):
                if crc != (rows[-1]["png8_crc32"] if rows else -1):
                    raise ValueError("PNG8 checksum changed without a fresh image")
        if "wake_us" in current:
            if not current["scheduled_us"] <= current["wake_us"] <= current["elapsed_us"]:
                raise ValueError(f"inconsistent clock at tick {current['ticks']}")
            if rows and current["wake_us"] < rows[-1]["elapsed_us"]:
                raise ValueError(f"wake precedes previous completion at tick {current['ticks']}")
        if rows:
            for key in current:
                if key not in ("width", "height", "png8_crc32", "crowd_fade") and current[key] < rows[-1][key]:
                    raise ValueError(f"{key} decreased at tick {current['ticks']}")
        rows.append(current)
    if len(rows) < 2:
        raise ValueError("need at least two ticks")
    return rows


GAP_COLUMNS = ("tick", "end_ms", "gap_ms", "to_wake_ms", "work_ms", "write_ms", "place_wait_ms", "next_ms",
               "wake_offset_ms", "expired_ticks", "empty_ticks", "skipped_ticks", "shm_waits",
               "paint_cpu_ms", "paint_ms", "encode_ms", "encode_cpu_ms", "write_cpu_ms",
               "worker_misses", "encoded_after_miss_ms")


def gap_timing(first, previous_tick, last):
    """Split a completion gap at the final wake. The worker can overlap earlier ticks."""
    def delta_ms(key, since):
        return (last[key] - since[key]) / 1000 if key in last else None

    wake = last.get("wake_us")
    misses = last["worker_misses"] - first["worker_misses"] if "worker_misses" in last else None
    # Match exactly one empty tick to its next fresh composite. A resize can
    # discard that job. Encoding can finish before the channel sees the result.
    after_miss = None
    if (misses == 1 and "encoded_us" in last and last["ticks"] == first["ticks"] + 2
            and previous_tick["worker_misses"] == last["worker_misses"]
            and last["skies"] == first["skies"] + 1 and last["encoded_us"] > first["encoded_us"]
            and "resizes" in last and last["resizes"] == first["resizes"]):
        after_miss = (last["encoded_us"] - previous_tick["worker_miss_us"]) / 1000
    return dict(
        gap_ms=delta_ms("elapsed_us", first),
        to_wake_ms=(wake - first["elapsed_us"]) / 1000 if wake is not None else None,
        work_ms=(last["elapsed_us"] - wake) / 1000 if wake is not None else None,
        wake_offset_ms=(wake - last["scheduled_us"]) / 1000 if wake is not None else None,
        expired_ticks=last["expired_ticks"] - first["expired_ticks"],
        # A resize can cancel an upload or reuse the visible image between fresh placements.
        write_ms=delta_ms("write_us", previous_tick),
        write_cpu_ms=delta_ms("write_cpu_us", previous_tick),
        place_wait_ms=delta_ms("place_wait_us", previous_tick),
        # Painting and encoding are credited when an upload starts.
        paint_ms=delta_ms("paint_us", first),
        paint_cpu_ms=delta_ms("paint_cpu_us", first),
        encode_ms=delta_ms("encode_us", first),
        encode_cpu_ms=delta_ms("encode_cpu_us", first),
        worker_misses=misses,
        encoded_after_miss_ms=after_miss,
    )


def batch_gaps(rows, above_ms, windows=None):
    """Split completion intervals at the wake of the tick that closed each gap."""
    if not math.isfinite(above_ms) or above_ms < 0:
        raise ValueError("expected a finite, nonnegative gap threshold in ms")
    if not {"wake_us", "scheduled_us", "expired_ticks", "shm_waits"} <= rows[0].keys():
        raise ValueError("need a new --trace with wake_us to split sender gaps")
    updates = [i for i, row in enumerate(rows) if row["batches"] > (rows[i-1]["batches"] if i else 0)]
    for j, (a, b) in enumerate(zip(updates, updates[1:])):
        first, last = rows[a], rows[b]
        start, end = first["elapsed_us"], last["elapsed_us"]
        if (end - start) / 1000 <= above_ms:
            continue
        if windows and not any(lo * 1e6 <= start and end < hi * 1e6 for lo, hi in windows):
            continue
        following = rows[updates[j+2]]["elapsed_us"] if j+2 < len(updates) else None
        yield dict(
            tick=last["ticks"], end_ms=end / 1000,
            next_ms=(following - end) / 1000 if following is not None else None,
            empty_ticks=b - a - 1,
            skipped_ticks=last["skipped_ticks"] - first["skipped_ticks"],
            shm_waits=last["shm_waits"] - first["shm_waits"],
            **gap_timing(first, rows[b-1], last),
        )


def fresh_rows(rows, start=0, end=math.inf):
    """Exclude batches that only place the previous image at a new size."""
    return [
        r for i, r in enumerate(rows)
        if start * 1e6 <= r["elapsed_us"] < end * 1e6 and r["skies"] > (rows[i-1]["skies"] if i else 0)
    ]


def delay_then_catch_up(first_us, second_us, fps):
    """At least a quarter period late, then at least a quarter period early."""
    # Compare integer microseconds without rounding the target period.
    return first_us * fps * 4 >= 5_000_000 and second_us * fps * 4 <= 3_000_000


def interval_stats(intervals, fps):
    """Fresh image intervals in milliseconds. Use the same thresholds for any grouping."""
    errors = sorted(abs(g - 1000 / fps) for g in intervals)
    return dict(
        fresh_p95_error_ms=errors[math.ceil(.95 * len(errors)) - 1] if errors else None,
        fresh_p99_error_ms=errors[math.ceil(.99 * len(errors)) - 1] if errors else None,
        fresh_short=sum(g * fps < 500 for g in intervals),
        fresh_late=sum(g * fps > 1500 for g in intervals),
    )


def motion_timing(fresh, steps, intervals, fps, speed):
    """Compare the camera's progress with time between fresh sender completions."""
    # A two-tick step can be right for half rate, or a jump if two
    # placements finished close together. Normalize for camera speed.
    errors = [step / speed - gap for step, gap in zip(steps, intervals)]
    ranked = sorted(map(abs, errors))
    peak = max(range(len(errors)), key=lambda i: abs(errors[i]), default=None)
    return dict(
        motion_error_p95_ms=ranked[math.ceil(.95 * len(ranked)) - 1] if ranked else None,
        motion_ahead=sum(error * fps > 500 for error in errors),
        motion_behind=sum(error * fps < -500 for error in errors),
        motion_peak_end_ms=fresh[peak+1]["elapsed_us"] / 1000 if peak is not None else None,
        motion_peak_step_ms=steps[peak] / speed if peak is not None else None,
        motion_peak_gap_ms=intervals[peak] if peak is not None else None,
    )


def handoff_errors(rows, fresh, fps):
    """Compare the same pairs of fresh images at tick wake and at completion."""
    # write_us is cumulative. A canceled upload or resize between images
    # doesn't belong to the write on the tick that placed the next image.
    def write(row):
        i = row["ticks"] - 1
        return row["write_us"] - (rows[i-1]["write_us"] if i else 0)

    def p95(values):
        ordered = sorted(abs(v) / 1000 for v in values)
        return ordered[math.ceil(.95 * len(ordered)) - 1] if ordered else None

    period = 1e6 / fps
    wake, change, residual = [], [], []
    for a, b in zip(fresh, fresh[1:]):
        # A long write can stretch one interval and shorten the next.
        # Remove the signed change before taking absolute errors or ranks.
        delta = write(b) - write(a)
        wake.append(b["wake_us"] - a["wake_us"] - period)
        change.append(delta)
        residual.append(b["elapsed_us"] - a["elapsed_us"] - period - delta)
    return dict(fresh_wake_p95_error_ms=p95(wake), fresh_write_change_p95_ms=p95(change),
                fresh_residual_p95_error_ms=p95(residual))


def poses(rows, start=0, end=math.inf):
    """Simulation times of new composites in a wall-clock interval, in microseconds."""
    return [r["pose_us"] for r in fresh_rows(rows, start, end)]


def check_clock(fps, speed):
    if not (1 <= fps <= 60 and int(fps) == fps and 0.05 <= speed <= 4):
        raise ValueError("expected integer fps in 1..60 and speed in 0.05..4")


def scheduled_ticks(samples, fps, speed, *, from_start=True):
    """Check the unpaced Filtered clock. Missing whole ticks are allowed."""
    check_clock(fps, speed)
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


def check_deadlines(rows, fps):
    """The input clock retains its original schedule during a budget wait."""
    period_ns = round(1e9 / fps)
    for row in rows:
        slot = row["ticks"] - 1 + row["expired_ticks"]
        if row["scheduled_us"] != slot * period_ns // 1000:
            raise ValueError(f"incorrect deadline at tick {row['ticks']} for {fps:g} fps")


def check_upload_spacing(rows, mbps, start=0, end=math.inf):
    """Check every upload. Return the least spare time within the selected window."""
    if not 0 < mbps <= 1e6:
        raise ValueError("expected a positive upload budget up to 1e6 Mb/s")
    if "wake_us" not in rows[0] or rows[-1].get("shared_bytes") or rows[-1].get("edits"):
        raise ValueError("need an inline Filtered trace with wake_us")
    # Count the bytes even if a resize interrupted an upload before placement.
    # The sender floors a positive rate at 1 Mb/s.
    total = 0
    previous_end = earliest = None
    margins = []
    for row in rows:
        size = row["upload_bytes"] - total
        if not size:
            continue
        if previous_end is not None:
            margin = row["wake_us"] - earliest
            # Timestamps truncate to microseconds. Charges round to nanoseconds.
            if margin < -1.001:
                raise ValueError(f"upload before budget at tick {row['ticks']}")
            if start * 1e6 <= previous_end and row["elapsed_us"] < end * 1e6:
                margins.append(margin)
        previous_end = row["elapsed_us"]
        earliest = row["wake_us"] + 8 * size / max(1, mbps)
        total = row["upload_bytes"]
    return min(margins, default=None)


def summarize(rows, start=0, end=math.inf, *, check_poses=None, check_pacing=None):
    if check_poses is not None and check_pacing is not None:
        raise ValueError("choose one Filtered clock check")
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
    if "crowd_changes" in first:
        result["crowd_changes"] = delta("crowd_changes")
        result["max_crowd_fade"] = max(r["crowd_fade"] for r in ticks)
    fresh_hz = None
    if "pose_us" in first and rows[-1]["pose_us"] > 0:
        fresh = fresh_rows(rows, start, end)
        samples = [r["pose_us"] for r in fresh]
        steps = [(b - a) / 1000 for a, b in zip(samples, samples[1:])]
        result["pose_first_ms"] = steps[0] if steps else None
        result["pose_min_ms"] = min(steps, default=None)
        result["pose_max_ms"] = max(steps, default=None)
        if check_poses is not None or check_pacing is not None:
            result["pose_steps"] = len(steps)
            if check_pacing is not None:
                fps, speed, mbps = check_pacing
                check_clock(fps, speed)
                result["min_budget_slack_us"] = check_upload_spacing(rows, mbps, start, end)
                check_deadlines(rows, fps)
                if any(step <= 0 for step in steps):
                    raise ValueError("paced camera pose did not advance")
            else:
                fps, speed = check_poses
                slots = scheduled_ticks(samples, fps, speed, from_start=start == 0 and end == math.inf)
                result["pose_multi_tick_steps"] = sum(b - a > 1 for a, b in zip(slots, slots[1:]))
            result["sender_gt25"] = sum(g > 25 for g in gaps)
            result["sender_gt_two_periods"] = sum(g * fps > 2000 for g in gaps)
            # Include the short recovery after a stall and any missed ticks.
            intervals = [(b["elapsed_us"] - a["elapsed_us"]) / 1000 for a, b in zip(fresh, fresh[1:])]
            result.update(interval_stats(intervals, fps))
            if check_poses is not None and "wake_us" in first:
                result.update(handoff_errors(rows, fresh, fps))
            if check_pacing is not None:
                p95 = math.ceil(.95 * len(intervals)) - 1
                result["fresh_p95_ms"] = sorted(intervals)[p95] if intervals else None
                result["fresh_worst_ms"] = max(intervals, default=None)
            result.update(motion_timing(fresh, steps, intervals, fps, speed))
            # Exclude startup and any empty ticks after the final image.
            span = fresh[-1]["elapsed_us"] - fresh[0]["elapsed_us"] if intervals else 0
            if span:
                fresh_hz = len(intervals) * 1e6 / span
    elif check_poses is not None:
        raise ValueError("need an unpaced Filtered trace with advancing pose_us")
    elif check_pacing is not None:
        raise ValueError("need a paced Filtered trace with advancing pose_us")
    for stage in ("process", "paint", "encode", "write"):
        result[stage + "_cpu_pct"] = 100 * delta(stage + "_cpu_us") / elapsed
    for stage in ("paint", "encode", "write"):
        result[stage + "_ms"] = delta(stage + "_us") / 1000
    if "place_wait_us" in first:
        result["place_wait_ms"] = delta("place_wait_us") / 1000
    if check_poses is not None or check_pacing is not None:
        result["fresh_hz"] = fresh_hz
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--window", action="append", nargs=2, type=float, metavar=("START", "END"),
                        help="also summarize ticks between these seconds (repeatable)")
    clock = parser.add_mutually_exclusive_group()
    clock.add_argument("--check-poses", nargs=2, type=float, metavar=("FPS", "SPEED"),
                       help="check unpaced Filtered camera times and count multi-tick steps and sender gaps")
    clock.add_argument("--check-pacing", nargs=3, type=float, metavar=("FPS", "SPEED", "MBPS"),
                       help="check capped Filtered upload spacing and measure camera steps against actual gaps")
    parser.add_argument("--gaps-above", type=float, metavar="MS",
                        help="list sender gaps strictly over MS instead of the summary")
    args = parser.parse_args()

    def cell(name, value):
        if value is None:
            return ""
        if args.check_poses or args.check_pacing or args.gaps_above is not None:
            if isinstance(value, int):
                return str(value)
            if name.endswith(("_ms", "_us")) or name == "fresh_hz":
                return f"{value:.3f}"
        return f"{value:.2f}"

    try:
        with args.trace.open(newline="") as f:
            rows = read_trace(f)
        if any(not 0 <= start < end for start, end in args.window or []):
            parser.error("expected 0 <= START < END")
        checks = dict(check_poses=args.check_poses, check_pacing=args.check_pacing)
        all_ticks = summarize(rows, **checks)
        if args.gaps_above is not None:
            gaps = list(batch_gaps(rows, args.gaps_above, args.window))
            writer = csv.DictWriter(sys.stdout, GAP_COLUMNS, lineterminator="\n")
            writer.writeheader()
            for gap in gaps:
                writer.writerow({key: cell(key, value) for key, value in gap.items()})
            return
        print("interval," + ",".join(all_ticks))
        for start, end in [(0, math.inf)] + (args.window or []):
            label = "recorded" if math.isinf(end) and not start else f"{start:g}-{end:g}s"
            values = all_ticks if label == "recorded" else summarize(rows, start, end, **checks)
            print(label + "," + ",".join(cell(k, v) for k, v in values.items()))
    except (OSError, csv.Error, KeyError, ValueError, TypeError) as error:
        parser.error(f"{args.trace}: {error}")


if __name__ == "__main__":
    main()
