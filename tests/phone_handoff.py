#!/usr/bin/env python3
"""Compare PNG8 transfers, image scales, palettes, densities or adaptive policies in one Rex pane on a Mac.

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
from flight_profile import batch_gaps, check_deadlines, field_raster, fresh_rows, interval_stats, summarize

SCALE = 0.25
BUDGET_MBPS = 15
FOCUS = {"base": (placement.PHONE_SCALE, "standard"), "large": (SCALE, "standard"),
         "gradient": (SCALE, "gradient")}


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


def paced_gaps(rows, images):
    """Report sender timing separately from changes in the 1x camera schedule."""
    forced = long_gaps = recovered = 0
    pair = None
    previous_error = previous_gap = previous_step = 0
    for a, b in zip(images, images[1:]):
        gap = b["elapsed_us"] - a["elapsed_us"]
        if gap > 50_000:
            long_gaps += 1
            # Only charge the bytes of a itself, even if a resize interrupted
            # another upload. Subtract time already spent sending a. Allow
            # for timestamp truncation as in flight_profile.check_upload_spacing.
            size = a["upload_bytes"] - (rows[a["ticks"] - 2]["upload_bytes"] if a["ticks"] > 1 else 0)
            remaining = 8 * size / BUDGET_MBPS - (a["elapsed_us"] - a["wake_us"])
            if remaining > 50_000 + 1.001:
                forced += 1
        # Delay relative to the intended step, then a shorter interval that
        # makes some of it back. Ignore pairs spanning a viewport change.
        step = b["pose_us"] - a["pose_us"]
        error = gap - step if a["resizes"] == b["resizes"] else 0
        caught_up = min(previous_error, -error)
        # Ignore sub-resolution differences between the truncated clock
        # and rounded poses. The report displays hundredths of a millisecond.
        if caught_up >= 10 and caught_up > recovered:
            recovered = caught_up
            pair = (f"  largest delay then catch-up at {a['elapsed_us'] / 1e6:.3f}s  "
                    f"sender {previous_gap / 1000:.2f}/{gap / 1000:.2f} ms  "
                    f"camera {previous_step / 1000:.2f}/{step / 1000:.2f} ms  "
                    f"fade {a['crowd_fade'] / 10:.1f}%")
        previous_error, previous_gap, previous_step = error, gap, step
    if long_gaps:
        yield f"  budget alone required >50 ms for at least {forced}/{long_gaps} long sender intervals"
    if pair:
        yield pair


def paced_report(rows, stats):
    # A byte budget can place a frame between ticks. Measure how well camera
    # time tracks actual placements instead of scoring every long gap as late.
    yield (f"  p95 camera step vs sender interval error {stats['motion_error_p95_ms']:.2f} ms  "
           f"longest interval {stats['fresh_worst_ms']:.1f} ms")
    # One inline image at most per tick. A resize can interrupt an upload.
    # Count only completed uploads, but include all time spent writing.
    allowance = BUDGET_MBPS * 1_000_000 // (8 * 30)
    sent = written = uploads = large = longest = 0
    for row in rows:
        if row["uploads"] > uploads and row["upload_bytes"] - sent > allowance:
            large += 1
        longest = max(longest, row["write_us"] - written)
        sent, written, uploads = row["upload_bytes"], row["write_us"], row["uploads"]
    yield (f"  {large}/{uploads} uploads above {allowance:,} B per frame  "
           f"longest write {longest / 1000:.2f} ms")
    images = fresh_rows(rows)
    yield from paced_gaps(rows, images)

    def changes(key):
        return [f"{b['elapsed_us']/1e6:.2f}s" for a, b in zip(rows, rows[1:]) if b[key] != a[key]]

    for name, key in (("density", "crowd_changes"), ("rate", "rate_changes")):
        at = changes(key)
        yield f"  {name} changes {', '.join(at) if at else 'none'}"
    fade = changes("crowd_fade")
    since = f" from {fade[-1]}" if fade else ""
    yield (f"  peak fade of optional galaxies {stats['max_crowd_fade'] / 10:.1f}%  "
           f"final {rows[-1]['crowd_fade'] / 10:.1f}%{since}  "
           f"expired ticks {rows[-1]['expired_ticks']}  skipped ticks {rows[-1]['skipped_ticks']}")
    for start, end in ((0, 10), (10, 20), (20, 30), (23, 27)):
        times = [r["elapsed_us"] for r in images if start * 1e6 <= r["elapsed_us"] < end * 1e6]
        span = times[-1] - times[0] if times else 0
        hz = f"{(len(times) - 1) * 1e6 / span:.2f} Hz" if span else "no interval"
        yield f"  {start:>2}-{end}s  {len(times)} fresh  {hz}"


@dataclass
class Run:
    medium: str
    rows: list
    before: str = ""
    traffic: Optional[meter.Traffic] = None
    scale: float = SCALE
    policy: Optional[str] = None
    crowd: Optional[float] = None
    palette: Optional[str] = None

    def describe(self):
        last = self.rows[-1]
        label = f"{self.medium}  scale={self.scale}"
        if self.palette:
            label += f"  palette={self.palette}"
        if self.crowd is not None:
            label += f"  crowd={self.crowd:g}"
            if last.get("crowd_changes") or last.get("rate_changes") or any(r.get("crowd_fade") for r in self.rows):
                raise ValueError("unexpected adaptation in a fixed-density flight")
        if self.policy:
            if not {"crowd_changes", "crowd_fade"} <= last.keys():
                raise ValueError("rebuild hubble-hd to record adaptive transitions")
            stats = summarize(self.rows, check_pacing=(30, 1, BUDGET_MBPS))
            if self.policy == "1" and (last["crowd_changes"] or stats["max_crowd_fade"]):
                raise ValueError("unexpected density change in the rate-only control")
            label += f"  adaptive={self.policy}  mbps={BUDGET_MBPS}"
        else:
            stats = summarize(self.rows, check_poses=(30, 1))
        if stats["fresh_hz"] is None:
            raise ValueError("no elapsed time between placements")
        lines = [
            f"{label}  resizes={last['resizes']}",
            placement.pane_history(self.rows, self.scale),
            f"  {last['skies']} fresh  {stats['fresh_hz']:.2f} Hz  {stats['fresh_late']} gaps >50 ms  "
            f"{stats['process_cpu_pct']:.1f}% Hubble CPU  {last['shm_waits']} shared waits",
        ]
        write = f"total write time {last['write_us'] / 1000:.1f} ms"
        upload = f"  PTY upload bytes {last['upload_bytes']}  shared bytes {last['shared_bytes']}"
        if self.policy:
            lines.append(f"{upload}  {write}")
            lines.extend(paced_report(self.rows, stats))
        else:
            lines.append(f"  p95 timing error {stats['fresh_p95_error_ms']:.2f} ms  "
                         f"p99 {stats['fresh_p99_error_ms']:.2f} ms  "
                         f"{stats['fresh_short']} gaps below half a period  {write}")
            lines.append(upload)
            if "fresh_wake_p95_error_ms" in stats:
                lines.append(f"  p95 wake interval error {stats['fresh_wake_p95_error_ms']:.2f} ms  "
                             f"write change {stats['fresh_write_change_p95_ms']:.2f} ms  "
                             f"remaining error {stats['fresh_residual_p95_error_ms']:.2f} ms")
            lines.extend(sender_windows(self.rows))
            if self.medium == "png8" and last.get("worker_misses") and "encoded_us" in last:
                delays = [g["encoded_after_miss_ms"] for g in batch_gaps(self.rows, 0)
                          if g["encoded_after_miss_ms"] is not None]
                lines.append(f"  Worker misses {last['worker_misses']}  isolated with a following image {len(delays)}  "
                             f"finished encoding 0–5 ms after the check {sum(0 <= ms <= 5 for ms in delays)}")
        if stats["motion_ahead"] or stats["motion_behind"]:
            lines.append(f"  Camera step differs from sender gap by >½ period  "
                         f"ahead {stats['motion_ahead']}  behind {stats['motion_behind']}\n"
                         f"  Largest difference at {stats['motion_peak_end_ms'] / 1000:.3f}s  "
                         f"camera {stats['motion_peak_step_ms']:.2f} ms  sender {stats['motion_peak_gap_ms']:.2f} ms")
        if self.traffic is None:
            return "\n".join(lines)
        return "\n".join(lines + [
            f"  helper bytes out per fresh image {self.traffic.bytes_out / last['skies']:.1f}  "
            f"last flight sample {self.traffic.past_exit:.3f} s after exit",
            f"  before {self.before}",
            *(f"  {label} {data}" for label, data in self.traffic.intervals),
        ])


def record(target, medium, scale=SCALE, policy=None, crowd=None, palette=None):
    with (meter.samples(target.pid) if target is not None else nullcontext()) as take:
        if take is not None:
            idle, start = take(), take()
            meter.step(idle, start)
        result = placement.run_flight(scale, 0, medium, adaptive=policy or "0",
                                      mbps=BUDGET_MBPS if policy else 0, crowd=crowd, palette=palette)
        finished = time.monotonic()
        rows = placement.read_flight(result)
        last = rows[-1]
        if not last["limit_reached"]:
            return None
        run = Run(medium, rows, scale=scale, policy=policy, crowd=crowd, palette=palette)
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
    if not quiet and runs[0].traffic is not None:
        return "Stream changed or unconfirmed. Read the flights separately."
    sizes = {(r["width"], r["height"]) for run in runs for r in run.rows}
    if any(run.rows[-1]["resizes"] for run in runs) or len(sizes) != 1:
        return "Pane changed. Read the flights separately."
    if any(r["uploads"] != r["skies"] for run in runs for r in run.rows):
        return "Upload and fresh image counts differ. Read the flights separately."
    if any(run.traffic is not None and not run.traffic.bytes_out for run in runs):
        return "No outbound traffic in a flight. Check which helper serves this pane."
    if runs[0].policy:
        if not any(row["crowd_fade"] for run in runs for row in run.rows):
            return "No placed image recorded a fade. This pair did not exercise the density change."
        return "Pacing can change camera positions. Compare whole flights and the 23-27s window separately."
    a, b = (fresh_rows(run.rows) for run in runs)
    if [r["pose_us"] for r in a] != [r["pose_us"] for r in b]:
        return "Camera positions or images differ. Read the flights separately."
    same_images = all(x["png8_crc32"] == y["png8_crc32"] for x, y in zip(a, b))
    if runs[0].palette:
        by_choice = {(run.scale, run.palette): run for run in runs}
        reference = by_choice.pop((SCALE, "compact"), None)
        if (reference is None or len(by_choice) != 1 or next(iter(by_choice)) not in FOCUS.values()
                or same_images or any(run.medium != "png8" or run.crowd != 0.5 for run in runs)):
            return "Expected distinct PNG8 settings at half density. Read the flights separately."
        trial = next(iter(by_choice.values()))
        if trial.traffic is None:
            return "The two flights used different PNG8 settings at matching positions."
        label = f"{trial.palette} at {trial.scale} vs compact at {reference.scale}"
        matched = "camera positions"
    elif runs[0].crowd is not None:
        if (same_images or {run.crowd for run in runs} != {1, 0.5}
                or any(run.medium != "png8" or run.scale != placement.PHONE_SCALE for run in runs)):
            return "Expected two distinct skies at the same scale. Read the flights separately."
        trial, reference = sorted(runs, key=lambda run: run.crowd)
        if trial.traffic is None:
            return "The two flights drew different skies at matching positions."
        label = "crowd=0.5 vs crowd=1"
        matched = "camera positions"
    elif runs[0].scale != runs[1].scale:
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


def compare(reverse=False, visual=False, scales=False, adaptive=False, density=False, focus=None):
    target = None if visual else traffic_target()
    if focus:
        order = [("png8", scale, dict(crowd=0.5, palette=palette))
                 for scale, palette in ((SCALE, "compact"), FOCUS[focus])]
    elif adaptive:
        order = [("png8", placement.PHONE_SCALE, dict(policy=policy)) for policy in ("1", "crowd")]
    elif density:
        order = [("png8", placement.PHONE_SCALE, dict(crowd=crowd)) for crowd in (1, 0.5)]
    elif scales:
        order = [("png8", scale, {}) for scale in (placement.PHONE_SCALE, SCALE)]
    else:
        order = [(medium, SCALE, {}) for medium in ("png8", "shm-png8")]
    if reverse:
        order.reverse()
    note = ("Traffic measurement off. Three seconds between flights." if visual else
            "Keep the pane idle until the report appears. Three extra samples follow each flight.")
    print("Two 30-second flights targeting 30 Hz, seed 3. Use an unmetered link.\n"
          f"{note}\n"
          "A key or click during a flight stops the pair. Use Ctrl-C during the pause.", flush=True)
    if adaptive:
        print(f"Both use a {BUDGET_MBPS} Mb/s terminal budget. Gaps include deliberate pacing.\n"
              "Watch the background at the start and motion near the end. Note any pauses or brief stutters.", flush=True)
    if density:
        print("Only the number of distant galaxies changes. No adaptation or upload limit.", flush=True)
    if focus:
        print("Half density, no adaptation or upload limit. Watch the halo on the left near 8s "
              "and motion near 25s. Settings follow both flights.", flush=True)
    runs, reports = [], []
    try:
        for number, (medium, scale, options) in enumerate(order, 1):
            # Keep palette and density choices out of the opening labels.
            extra = "" if focus else f" scale={scale}"
            if adaptive:
                extra += f" adaptive={options['policy']}"
            print(f"{number}. {medium}{extra}", flush=True)
            run = record(target, medium, scale, **options)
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
    if not adaptive:
        print(placement.compare_images(*(run.rows for run in runs), compare_bytes=scales or density or bool(focus)))
        if visual and not (density or focus):
            return
    quiet = None
    if not visual:
        message, quiet = meter.stream_report(target, final)
        print(message)
    print(comparison(runs, quiet))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    pair = parser.add_mutually_exclusive_group()
    pair.add_argument("--scales", action="store_true", help="compare inline PNG8 at 0.21875 then 0.25")
    pair.add_argument("--focus", choices=FOCUS, nargs="?", const="gradient",
                      help="compare compact at 0.25 with gradient (default), large (standard at 0.25) "
                           "or base (standard at 0.21875), all at half density")
    pair.add_argument("--density", action="store_true",
                      help="compare fixed crowd=1 then 0.5 at 0.21875 with no cap or adaptation")
    pair.add_argument("--adaptive", action="store_true",
                      help=f"compare rate only then fade first at 0.21875 with a {BUDGET_MBPS} Mb/s PNG8 budget")
    parser.add_argument("--reverse", action="store_true", help="run the chosen pair in reverse order")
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
    compare(args.reverse, args.visual, args.scales, args.adaptive, args.density, args.focus)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit(130)
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, IndexError, csv.Error) as error:
        sys.exit(f"Cannot compare Rex handoffs. {error}")
