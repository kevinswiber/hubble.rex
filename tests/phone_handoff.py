#!/usr/bin/env python3
"""Compare PNG8 transfers or image scales in one Rex pane on a Mac.

Two 30-second flights. Use an unmetered link even with --visual. A key or
click during a flight cancels the comparison. Only Hubble reads the terminal.
No trace or server log is saved.
"""
import argparse
from contextlib import nullcontext
import csv
from dataclasses import dataclass
import subprocess
import sys
import time
from typing import Optional

import placement
import rex_traffic as meter
from flight_profile import check_deadlines, field_raster, fresh_rows, interval_stats, summarize

SCALE = 0.25


def sender_windows(rows):
    """Bucket by completion so a stall across a boundary is counted exactly once."""
    times = [r["elapsed_us"] for r in fresh_rows(rows)]
    yield f"  First image {times[0] / 1000:.1f} ms. Sender gaps by end time"
    windows = [[], [], []]
    for a, b in zip(times, times[1:]):
        windows[min(b // 10_000_000, 2)].append(((b - a) / 1000, b))
    for label, gaps in zip(("0-10s", "10-20s", "20-end"), windows):
        if not gaps:
            yield f"  {label}  no gaps ended here"
            continue
        stats = interval_stats([g for g, _ in gaps], 30)
        longest, end = max(gaps, key=lambda pair: pair[0])
        yield (f"  {label:>6}  n={len(gaps)}  p95 error {stats['fresh_p95_error_ms']:.2f} ms  "
               f"short {stats['fresh_short']}  late {stats['fresh_late']}  "
               f"max {longest:.1f} ms at {end / 1e6:.3f}s")


@dataclass
class Run:
    medium: str
    rows: list
    before: str = ""
    traffic: Optional[meter.Traffic] = None
    scale: float = SCALE

    def describe(self):
        last = self.rows[-1]
        stats = summarize(self.rows, check_poses=(30, 1))
        if stats["fresh_hz"] is None:
            raise ValueError("no elapsed time between placements")
        lines = [
            f"{self.medium}  scale={self.scale}  resizes={last['resizes']}",
            placement.pane_history(self.rows, self.scale),
            f"  {last['skies']} fresh  {stats['fresh_hz']:.2f} Hz  {stats['fresh_late']} gaps >50 ms  "
            f"{stats['process_cpu_pct']:.1f}% Hubble CPU  {last['shm_waits']} shared waits",
            f"  p95 timing error {stats['fresh_p95_error_ms']:.2f} ms  "
            f"p99 {stats['fresh_p99_error_ms']:.2f} ms  "
            f"{stats['fresh_short']} gaps below half a period  "
            f"total write time {last['write_us'] / 1000:.1f} ms",
            f"  PTY upload bytes {last['upload_bytes']}  shared bytes {last['shared_bytes']}",
        ]
        if "fresh_wake_p95_error_ms" in stats:
            lines.append(f"  p95 wake interval error {stats['fresh_wake_p95_error_ms']:.2f} ms  "
                         f"write change {stats['fresh_write_change_p95_ms']:.2f} ms  "
                         f"remaining error {stats['fresh_residual_p95_error_ms']:.2f} ms")
        lines.extend(sender_windows(self.rows))
        if self.traffic is None:
            return "\n".join(lines)
        return "\n".join(lines + [
            f"  helper bytes out per fresh image {self.traffic.bytes_out / last['skies']:.1f}  "
            f"last flight sample {self.traffic.past_exit:.3f} s after exit",
            f"  before {self.before}",
            *(f"  {label} {data}" for label, data in self.traffic.intervals),
        ])


def record(target, medium, scale=SCALE):
    with (meter.samples(target.pid) if target is not None else nullcontext()) as take:
        if take is not None:
            idle, start = take(), take()
            meter.step(idle, start)
        result = placement.run_flight(scale, 0, medium)
        finished = time.monotonic()
        rows = placement.read_flight(result)
        last = rows[-1]
        if not last["limit_reached"]:
            return None
        run = Run(medium, rows, scale=scale)
        if take is not None:
            run.traffic = meter.measure(take, start, finished, observe=True, after=3)
            run.before = meter.interval(idle, start)

    check_deadlines(rows, 30)
    images = fresh_rows(rows)
    if len(images) < 2 or len(images) != last["skies"] or any(r.get("png8_crc32", -1) < 0 for r in images):
        raise ValueError("need a PNG8 checksum for each fresh image in a complete flight")
    if (last["shared_bytes"] > 0) != (medium == "shm-png8"):
        raise ValueError("trace does not match the requested transfer")
    return run


def comparison(runs, quiet):
    # A missing image changes both totals. Never compare totals by lining up
    # row numbers or assume that two flights of the same duration are equal.
    if not quiet:
        return "Stream changed or unconfirmed. Read the flights separately."
    sizes = {(r["width"], r["height"]) for run in runs for r in run.rows}
    if any(run.rows[-1]["resizes"] for run in runs) or len(sizes) != 1:
        return "Pane changed. Read the flights separately."
    if any(r["uploads"] != r["skies"] for run in runs for r in run.rows):
        return "Upload and fresh image counts differ. Read the flights separately."
    a, b = (fresh_rows(run.rows) for run in runs)
    if [r["pose_us"] for r in a] != [r["pose_us"] for r in b]:
        return "Camera positions or images differ. Read the flights separately."
    same_images = all(x["png8_crc32"] == y["png8_crc32"] for x, y in zip(a, b))
    if runs[0].scale != runs[1].scale:
        # The checksum includes raster dimensions. Identical sequences would
        # suggest the scale change didn't take effect.
        width, height = sizes.pop()
        rasters = {field_raster(width, height, run.scale) for run in runs}
        if len(rasters) != 2 or same_images or any(run.medium != "png8" for run in runs):
            return "Expected two inline PNG8 sizes. Read the flights separately."
        trial, reference = sorted(runs, key=lambda run: run.scale)
        label = f"{trial.scale} vs {reference.scale}"
        matched = "camera positions"
    else:
        if not same_images:
            return "Camera positions or images differ. Read the flights separately."
        by_medium = {run.medium: run for run in runs}
        reference, trial = by_medium["png8"], by_medium["shm-png8"]
        label = "shared vs inline"
        matched = "images"
    if not all(run.traffic.bytes_out for run in runs):
        return "No outbound traffic in a flight. Check which helper serves this pane."
    change = 100 * (trial.traffic.bytes_out / reference.traffic.bytes_out - 1)
    return (f"Whole helper bytes out, {label} {change:+.1f}% over {len(a)} matched {matched}. "
            "Check idle and after traffic for other activity.")


def traffic_target():
    target = meter.helper()
    if len(target.apps) != 1:
        raise ValueError(f"Traffic comparison needs one app on built-in Tailscale. Found {len(target.apps)} "
                         "on this Mac's Rex server across all panes. Use --visual to compare playback "
                         "without measuring traffic, or --check to recheck the count.")
    return target


def compare(reverse=False, visual=False, scales=False):
    target = None if visual else traffic_target()
    if scales:
        order = [("png8", placement.PHONE_SCALE), ("png8", SCALE)]
    else:
        order = [("png8", SCALE), ("shm-png8", SCALE)]
    if reverse:
        order.reverse()
    note = ("Traffic measurement off. Three seconds between flights." if visual else
            "Keep the pane idle until the report appears. Three extra samples follow each flight.")
    print("Two 30-second flights at 30 Hz, seed 3. Use an unmetered link.\n"
          f"{note}\n"
          "A key or click during a flight stops the pair. Use Ctrl-C during the pause.", flush=True)
    runs, reports = [], []
    try:
        for number, (medium, scale) in enumerate(order, 1):
            print(f"{number}. {medium} scale={scale}", flush=True)
            run = record(target, medium, scale)
            if run is None:
                print("Stopped before the timer. No further flights.")
                return
            if not visual:
                final = meter.helper()
                if final != target:
                    raise ValueError("server, helper or connected Tailscale apps changed during the pair")
            reports.append(run.describe())
            runs.append(run)
            if visual and number == 1:
                time.sleep(3)
    finally:
        # Do not send a long report through the connection before measuring
        # the second flight. Keep a completed first result if the second stops.
        if reports:
            scope = "Traffic unmeasured." if visual else "Whole Mac Rex Tailscale helper."
            print(f"{scope} Sender times only. Pane pixels -> image pixels.")
            print("\n".join(reports))
    print(placement.compare_images(*(run.rows for run in runs), scales=scales))
    if visual:
        return
    message, quiet = meter.stream_report(target, final)
    print(message)
    print(comparison(runs, quiet))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scales", action="store_true", help="compare inline PNG8 at 0.21875 then 0.25")
    parser.add_argument("--reverse", action="store_true", help="send shared PNG8 first, or 0.25 first with --scales")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--visual", action="store_true", help="skip traffic measurement and allow multiple apps")
    mode.add_argument("--check", action="store_true", help="count apps on built-in Tailscale without flying")
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("run on the Mac hosting the Rex pane")
    if args.check:
        traffic_target()
        print("Found 1 app on built-in Tailscale on this Mac's Rex server. Peer route unknown. No flights started.")
        return
    if not sys.stdin.isatty() or not sys.stdout.isatty():
        parser.error("run in the Mac Rex terminal pane you are watching over Tailscale")
    compare(args.reverse, args.visual, args.scales)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, IndexError, csv.Error) as error:
        sys.exit(f"Cannot compare Rex handoffs. {error}")
