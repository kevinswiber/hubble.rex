#!/usr/bin/env python3
"""Match a marked Filtered trace to window or recording samples from the same flight."""

import argparse
import csv
import math
import sys
from pathlib import Path

from flight_profile import delay_then_catch_up, read_trace, scheduled_ticks


def read_samples(source):
    for row in csv.DictReader(source):
        yield int(row["sample_us"]), None if row["pose"] == "?" else int(row["pose"])


def align(rows, samples, fps=60, speed=1):
    """Match sent poses to readings. Each clock starts at its own first match."""
    updates = []
    for i, row in enumerate(rows):
        if "scheduled_us" in row and 1 <= fps <= 60:
            tick = i + row["expired_ticks"]
            if row["scheduled_us"] != tick * round(1e9 / fps) // 1000:
                raise ValueError("trace deadlines disagree with fps")
        if row["skies"] != len(updates):
            if (row["skies"] != len(updates) + 1
                    or row["batches"] != (rows[i-1]["batches"] if i else 0) + 1):
                raise ValueError("expected one new composite per update")
            updates.append(row)
    slots = scheduled_ticks([r["pose_us"] for r in updates], fps, speed)
    index = {slot: i for i, slot in enumerate(slots)}
    steps = []
    readings = {}
    first = previous = last_sample = None
    unreadable = outside = sample_gap = 0
    for when, pose in samples:
        if when < 0 or (last_sample is not None and when <= last_sample):
            raise ValueError("sample times must increase")
        # Include every sample between two distinct readings. Even a
        # damaged marker is evidence that the reader supplied a timestamp.
        if previous is not None:
            sample_gap = max(sample_gap, when - last_sample)
        last_sample = when
        if pose is None:
            unreadable += 1
            continue
        if pose not in index or not 0 <= pose <= 65535:
            raise ValueError(f"sampled pose {pose} absent from the marked sender trace")
        if previous is None:
            first, outside, origin = pose, unreadable, when
            unreadable = 0
        else:
            before, start = previous
            if pose < before:
                raise ValueError("sampled pose went backwards")
            if pose == before:
                readings[pose]["last_us"] = when - origin
                readings[pose]["reads"] += 1
                continue
            a, b = index[before], index[pose]
            skipped = pose - before - (b - a)
            unseen = b - a - 1
            # A window interval can cover several ordinary sender intervals.
            # Tie the longest one to its closing tick in the original trace.
            longest, tick = max(
                ((updates[i]["elapsed_us"] - updates[i-1]["elapsed_us"], updates[i]["ticks"])
                 for i in range(a + 1, b + 1)), key=lambda pair: pair[0])
            if unreadable:
                kind = "unknown"
            elif skipped and unseen:
                kind = "both"
            elif skipped:
                kind = "sender-skip"
            elif unseen:
                kind = "unsampled"
            else:
                kind = "consecutive"
            # The pose could change at any point after its last reading.
            # Measure repeated observations separately from the whole step.
            previous_reads = readings[before]
            steps.append(dict(before=before, after=pose, kind=kind, repeats=previous_reads["reads"] - 1,
                              repeat_ms=(previous_reads["last_us"] - previous_reads["first_us"]) / 1000,
                              unreadable=unreadable, skipped=skipped, unseen=unseen,
                              max_tick=tick, max_send_ms=longest / 1000,
                              sample_ms=(when - start) / 1000, sample_gap_ms=sample_gap / 1000,
                              sender_ms=(updates[b]["elapsed_us"] - updates[a]["elapsed_us"]) / 1000))
        readings[pose] = dict(first_us=when - origin, last_us=when - origin, reads=1,
                              unknown_before=unreadable)
        previous = pose, when
        unreadable = sample_gap = 0
    if not steps:
        raise ValueError("need at least two distinct readable poses")
    totals = dict(sent=len(slots), observed=len(steps)+1, first=first, last=previous[0],
                  before=index[first], after=len(slots)-index[previous[0]]-1,
                  outside_unknown=outside+unreadable, trailing_repeats=readings[previous[0]]["reads"] - 1)
    # Keep every send between the endpoints, including poses the observer
    # never read. A skipped camera slot has no send and therefore no row.
    start = updates[index[first]]["elapsed_us"]
    missing = dict(first_us=None, last_us=None, reads=0, unknown_before=0)
    table = [dict(pose=slots[i], sender_us=updates[i]["elapsed_us"] - start,
                  **readings.get(slots[i], missing))
             for i in range(index[first], index[previous[0]] + 1)]
    return totals, steps, table


def compare(rows, samples, fps=60, speed=1):
    """Compare intervals, never absolute timestamps from different clocks."""
    totals, steps, _ = align(rows, samples, fps, speed)
    return totals, steps


def spans(steps):
    # Both clocks start on the first readable pose and end on the first
    # reading of the last distinct pose. Count every interval, even jumps.
    sender = math.fsum(step["sender_ms"] for step in steps)
    sample = math.fsum(step["sample_ms"] for step in steps)
    return (f"sender_span_ms={sender:.3f} sample_span_ms={sample:.3f} span_delta_ms={sample-sender:.3f} "
            f"sample_max_ms={max(step['sample_ms'] for step in steps):.3f} "
            f"sample_gt_1s={sum(step['sample_ms'] > 1000 for step in steps)} "
            f"repeat_max_ms={max(step['repeat_ms'] for step in steps):.3f} "
            f"repeat_gt_1s={sum(step['repeat_ms'] > 1000 for step in steps)} "
            f"unreadable={sum(step['unreadable'] for step in steps)} "
            f"unseen={sum(step['unseen'] for step in steps)} "
            f"sample_gap_max_ms={max(step['sample_gap_ms'] for step in steps):.3f}")


def max_span_delta(table):
    """Find the largest increase in observed time relative to sender time, in µs."""
    # A stall can be followed by a catch-up before the end of the trace.
    # Subtract the lowest earlier difference to test every possible start.
    low, start = 0, table[0]["pose"]
    best = (0, None, None)
    for row in table:
        if row["first_us"] is None:
            continue
        delta = row["first_us"] - row["sender_us"]
        if delta - low > best[0]:
            best = (delta - low, start, row["pose"])
        if delta < low:
            low, start = delta, row["pose"]
    return best


def repeat_excess(table, fps):
    """How much longer did one image repeat than the sender took to reach the next reading?"""
    previous = None
    checks = over = largest = 0
    poses = "-"
    for row in table:
        if not row["reads"]:
            continue
        if previous is not None and not row["unknown_before"]:
            # Include all intervening sends. Count only the time covered
            # by repeat readings, excluding the gap to the first new image.
            held = previous["last_us"] - previous["first_us"]
            excess = held - (row["sender_us"] - previous["sender_us"])
            checks += 1
            if excess * fps > 1_000_000:
                over += 1
            if excess > largest:
                largest = excess
                poses = f'{previous["pose"]}..{row["pose"]}'
        previous = row
    return dict(repeat_checks=checks, repeat_excess_gt_period=over,
                max_repeat_excess_us=largest, repeat_excess_poses=poses)


def sampled_recoveries(table, fps):
    """Could one delay from sender to observer explain a long then short step?"""
    pairs = recoveries = fits = largest_us = 0
    middle = None
    for i in range(3, len(table)):
        # We need the preceding pose to bracket the start of A as well.
        prev, a, b, c = table[i-3:i+1]
        edges = ((prev, a), (a, b), (b, c))
        if not prev["reads"] or any(
                not y["reads"] or y["unknown_before"] or y["pose"] != x["pose"] + 1
                for x, y in edges):
            continue
        pairs += 1
        if not delay_then_catch_up(b["first_us"] - a["first_us"], c["first_us"] - b["first_us"], fps):
            continue
        recoveries += 1
        # Each change lies between the last old and first new reading.
        # Subtract its send time, then intersect all three ranges. A
        # different clock origin translates them together. Count ties as fits.
        lower = max(x["last_us"] - y["sender_us"] for x, y in edges)
        upper = min(y["first_us"] - y["sender_us"] for _, y in edges)
        if lower <= upper:
            fits += 1
        elif lower - upper > largest_us:
            largest_us, middle = lower - upper, b["pose"]
    return dict(bracketed_pairs=pairs, sample_recoveries=recoveries, constant_delay_fits=fits,
                max_separation_us=largest_us, separation_pose=middle)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("samples", type=Path)
    parser.add_argument("--fps", type=int, default=60)
    parser.add_argument("--speed", type=float, default=1)
    detail = parser.add_mutually_exclusive_group()
    detail.add_argument("--all", action="store_true", help="also show routine consecutive steps")
    detail.add_argument("--summary", action="store_true", help="compare matched time spans without listing gaps")
    detail.add_argument("--csv", action="store_true", help="export one row per sent image between matched endpoints")
    args = parser.parse_args()
    try:
        with args.trace.open() as source, args.samples.open() as samples:
            totals, steps, table = align(read_trace(source), read_samples(samples), args.fps, args.speed)
    except (KeyError, OSError, TypeError, ValueError) as error:
        parser.error(str(error))
    if args.csv:
        writer = csv.DictWriter(sys.stdout, table[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(table)
        return
    print(" ".join(f"{k}={v}" for k, v in totals.items()))
    if args.summary:
        growth, start, end = max_span_delta(table)
        poses = f"{start}..{end}" if start is not None else "-"
        checks = sampled_recoveries(table, args.fps)
        checks.update(repeat_excess(table, args.fps))
        extra = " ".join(f"{k}={v if v is not None else '-'}" for k, v in checks.items())
        print(f"{spans(steps)} max_span_delta_ms={growth / 1000:.3f} delta_poses={poses} {extra}")
        return
    print("before after  sender_ms  max_send_ms  max_tick  sample_ms  repeat_ms  sample_gap_ms  next_ms  repeats  unreadable  skipped  unseen  result")
    for i, step in enumerate(steps):
        if args.all or step["kind"] != "consecutive" or max(step["sender_ms"], step["sample_ms"]) > 1500/args.fps:
            following = f'{steps[i+1]["sample_ms"]:.3f}' if i+1 < len(steps) else "-"
            print(("{before:6} {after:5} {sender_ms:10.3f} {max_send_ms:12.3f} {max_tick:9} "
                   "{sample_ms:10.3f} {repeat_ms:10.3f} {sample_gap_ms:14.3f} {next:>8} "
                   "{repeats:8} {unreadable:11} {skipped:8} {unseen:7}  {kind}").format(next=following, **step))


if __name__ == "__main__":
    main()
