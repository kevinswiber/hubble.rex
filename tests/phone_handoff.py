#!/usr/bin/env python3
"""Compare inline and shared PNG8 in one remote Rex pane on a Mac.

Two 30-second flights, each followed by three more network samples. Use an
unmetered link. A key or click during a flight cancels the comparison.
Only Hubble reads the terminal. No trace or server log is saved.
"""
import argparse
import csv
from dataclasses import dataclass
import subprocess
import sys
import time

import placement
import rex_traffic as meter
from flight_profile import check_deadlines, fresh_rows, summarize

SCALE = 0.25


@dataclass
class Run:
    medium: str
    rows: list
    before: str
    traffic: meter.Traffic

    def describe(self):
        last = self.rows[-1]
        stats = summarize(self.rows, check_poses=(30, 1))
        if stats["fresh_hz"] is None:
            raise ValueError("no elapsed time between placements")
        return "\n".join([
            f"{self.medium}  resizes={last['resizes']}",
            placement.pane_history(self.rows, SCALE),
            f"  {last['skies']} fresh  {stats['fresh_hz']:.2f} Hz  {stats['fresh_late']} gaps >50 ms  "
            f"{stats['process_cpu_pct']:.1f}% Hubble CPU  {last['shm_waits']} shared waits",
            f"  p95 timing error {stats['fresh_p95_error_ms']:.2f} ms  "
            f"total write time {last['write_us'] / 1000:.1f} ms",
            f"  PTY upload bytes {last['upload_bytes']}  shared bytes {last['shared_bytes']}",
            f"  helper bytes out per fresh image {self.traffic.bytes_out / last['skies']:.1f}  "
            f"last flight sample {self.traffic.past_exit:.3f} s after exit",
            f"  before {self.before}",
            *(f"  {label} {data}" for label, data in self.traffic.intervals),
        ])


def record(target, medium):
    with meter.samples(target.pid) as take:
        idle, start = take(), take()
        meter.step(idle, start)
        result = placement.run_flight(SCALE, 0, medium)
        finished = time.monotonic()
        rows = placement.read_flight(result)
        last = rows[-1]
        if not last["limit_reached"]:
            return None
        traffic = meter.measure(take, start, finished, observe=True, after=3)

    check_deadlines(rows, 30)
    images = fresh_rows(rows)
    if len(images) < 2 or len(images) != last["skies"] or any(r.get("png8_crc32", -1) < 0 for r in images):
        raise ValueError("need a PNG8 checksum for each fresh image in a complete flight")
    if (last["shared_bytes"] > 0) != (medium == "shm-png8"):
        raise ValueError("trace does not match the requested transfer")
    return Run(medium, rows, meter.interval(idle, start), traffic)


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
    a, b = ([(r["pose_us"], r["png8_crc32"]) for r in fresh_rows(run.rows)] for run in runs)
    if a != b:
        return "Camera positions or images differ. Read the flights separately."
    counts = {run.medium: run.traffic.bytes_out for run in runs}
    if not all(counts.values()):
        return "No outbound traffic in a flight. Check which helper serves this pane."
    change = 100 * (counts["shm-png8"] / counts["png8"] - 1)
    return (f"Whole helper bytes out, shared vs inline {change:+.1f}% over {len(a)} matched images. "
            "Check idle and after traffic for other activity.")


def compare(reverse=False):
    target = meter.helper()
    if len(target.apps) != 1:
        raise ValueError("use one direct Tailscale app for the pair, or use rex_traffic.py --observe separately")
    order = ("shm-png8", "png8") if reverse else ("png8", "shm-png8")
    print("Two 30-second flights at 30 Hz, scale 0.25, seed 3. Use an unmetered link.\n"
          "Keep the pane idle until the report appears. Three extra samples follow each flight.\n"
          "A key or click during a flight stops the pair. Use Ctrl-C during the pause.", flush=True)
    runs, reports = [], []
    try:
        for number, medium in enumerate(order, 1):
            print(f"{number}. {medium}", flush=True)
            run = record(target, medium)
            if run is None:
                print("Stopped before the timer. No further flights.")
                return
            final = meter.helper()
            if final != target:
                raise ValueError("server, helper or connected Tailscale apps changed during the pair")
            reports.append(run.describe())
            runs.append(run)
    finally:
        # Do not send a long report through the connection before measuring
        # the second flight. Keep a completed first result if the second stops.
        if reports:
            print("Whole Mac Rex Tailscale helper. Sender times only. Pane pixels -> image pixels.")
            print("\n".join(reports))
    message, quiet = meter.stream_report(target, final)
    print(message)
    print(placement.compare_images(*(run.rows for run in runs)))
    print(comparison(runs, quiet))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reverse", action="store_true", help="send shared PNG8 first")
    args = parser.parse_args()
    if sys.platform != "darwin" or not sys.stdin.isatty() or not sys.stdout.isatty():
        parser.error("run in the Mac Rex terminal pane you are watching over Tailscale")
    compare(args.reverse)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, IndexError, csv.Error) as error:
        sys.exit(f"Cannot compare Rex handoffs. {error}")
