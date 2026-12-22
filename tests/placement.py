#!/usr/bin/env python3
"""Compare PNG8 placement times or mark one iPad flight for a separate recording.

Two 30-second flights use the same camera and frame rate. A key or click ends the
comparison. Hubble records sender times in memory. No Rex logs or recording
are needed for a comparison. With --mark-ipad, record on the device yourself.
"""

import argparse
import csv
import io
from itertools import groupby
from pathlib import Path
import subprocess
import sys
import tempfile

from flight_profile import delay_then_catch_up, field_raster, fresh_rows, gap_timing, read_trace, summarize


BINARY = Path(__file__).resolve().parents[1] / "rust/target/release/hubble-hd"
PHONE_SCALE = 0.21875
IPAD_SCALE = 0.2925
SETTINGS = ("scene=field", "seed=3", "mode=filtered", "fps=30", "speed=1", "detail=2")


def run_flight(scale, delay, medium, *, adaptive="0", mbps=0, crowd=None, palette=None, marked=False):
    # Leave the terminal attached to the child. Only the small CSV written
    # to standard error on exit goes through a pipe.
    settings = [] if crowd is None else [f"crowd={crowd:g}"]
    if palette is not None:
        settings.append(f"palette={palette}")
    if marked:
        settings.extend(["--overlay", "--mark-poses"])
    return subprocess.run([str(BINARY), *SETTINGS, *settings, f"adaptive={adaptive}", f"mbps={mbps}", "seconds=30",
                           f"format={medium}", f"scale={scale}", f"place_ms={delay}", "--trace"],
                          stderr=subprocess.PIPE, text=True)


def read_flight(result):
    if result.returncode:
        raise ValueError(result.stderr.strip() or f"Hubble exited with status {result.returncode}")
    rows = read_trace(io.StringIO(result.stderr))
    if "limit_reached" not in rows[-1] or "resizes" not in rows[-1]:
        raise ValueError("rebuild hubble-hd to record timer and resize outcomes")
    return rows


def flight(scale, delay, **options):
    return read_flight(run_flight(scale, delay, "png8", **options))


def pane_history(rows, scale):
    """A resize can stretch the old placement before any new image arrives."""
    history = []
    previous = 0
    for (width, height), group in groupby(rows, lambda r: (r["width"], r["height"])):
        samples = list(group)
        count = samples[-1]["skies"] - previous
        previous = samples[-1]["skies"]
        w, h = field_raster(width, height, scale)
        at = samples[0]["elapsed_us"] / 1e6
        history.append(f"  {at:.3f}s pane {width}x{height} -> {w}x{h} ({count} fresh)")
    if len(history) > 5:
        history[2:-2] = [f"  ... {len(history) - 4} more size changes ..."]
    return "\n".join(history)


def recovery_pairs(fresh):
    """Look for a long interval followed by a short one at normal camera speed."""
    eligible = pairs = below_late = 0
    previous = None
    for a, b in zip(fresh, fresh[1:]):
        # Only compare adjacent 30 Hz poses at one size. A skipped pose or a
        # resize breaks the pair even when the ending pane size is unchanged.
        if (b["ticks"] != a["ticks"] + 1 or b["resizes"] != a["resizes"]
                or b["expired_ticks"] != a["expired_ticks"]
                or b["pose_us"] - a["pose_us"] not in (33333, 33334)):
            previous = None
            continue
        gap = b["elapsed_us"] - a["elapsed_us"]
        if previous is not None:
            eligible += 1
            if delay_then_catch_up(previous, gap, 30):
                pairs += 1
                below_late += previous <= 50000
        previous = gap
    return pairs, eligible, below_late


def report(rows, scale, delay):
    """Use fresh placements for all intervals, even when a resize reuses an image."""
    fresh = fresh_rows(rows)
    if len(fresh) < 2:
        raise ValueError("too few fresh images to compare")
    summary = summarize(rows, check_poses=(30, 1))
    offsets = [r["elapsed_us"] - r["scheduled_us"] for r in fresh]
    if min(offsets) < delay * 1000 or (delay == 0 and rows[-1]["place_wait_us"]):
        raise ValueError("trace does not match the requested placement delay")
    if summary["fresh_hz"] is None:
        raise ValueError("no elapsed time between placements")
    start, end = max(zip(fresh, fresh[1:]), key=lambda pair: pair[1]["elapsed_us"] - pair[0]["elapsed_us"])
    gap = gap_timing(start, rows[end["ticks"] - 2], end)
    result = (
        f"scale={scale}  place_ms={delay}  resizes={rows[-1]['resizes']}\n"
        f"{pane_history(rows, scale)}\n"
        f"  first image {fresh[0]['elapsed_us'] / 1000:.1f} ms (tick {fresh[0]['ticks']})  "
        f"last pose {fresh[-1]['pose_us'] / 1e6:.3f}s  jumps {summary['pose_multi_tick_steps']}\n"
        f"  {len(fresh)} images  {summary['fresh_hz']:.3f} Hz  {summary['process_cpu_pct']:.1f}% CPU  "
        f"{rows[-1]['upload_bytes'] / 1e6:.2f} MB uploaded\n"
        f"  p95 error {summary['fresh_p95_error_ms']:.3f} ms  short {summary['fresh_short']}  "
        f"late {summary['fresh_late']}  expired {rows[-1]['expired_ticks']}\n"
        f"  mean offset {sum(offsets) / len(offsets) / 1000:.3f} ms  "
        f"longest {gap['gap_ms']:.3f} ms at {end['elapsed_us'] / 1e6:.3f} s\n"
        f"  closing tick write {gap['write_ms']:.3f} ms  placement wait {gap['place_wait_ms']:.3f} ms"
    )
    pairs, eligible, below_late = recovery_pairs(fresh)
    result += (f"\n  delay then catch-up {pairs}/{eligible} adjacent pairs  "
               f"{below_late} with neither gap over 50 ms")
    if "fresh_wake_p95_error_ms" in summary:
        result += (f"\n  p95 wake error {summary['fresh_wake_p95_error_ms']:.2f} ms  "
                   f"write change {summary['fresh_write_change_p95_ms']:.2f} ms  "
                   f"camera step vs sender gap error {summary['motion_error_p95_ms']:.2f} ms")
    if summary["fresh_late"] and gap["to_wake_ms"] is not None:
        result += (
            f"\n  gap split {gap['to_wake_ms']:.3f} ms before wake + {gap['work_ms']:.3f} ms on closing tick"
            f"\n  wake offset {gap['wake_offset_ms']:.3f} ms  closing write CPU {gap['write_cpu_ms']:.3f} ms"
            f"\n  ticks without a fresh image {end['ticks'] - start['ticks'] - 1}  expired in gap {gap['expired_ticks']}"
            f"\n  worker costs credited in gap (elapsed/CPU ms)"
            f"\n    paint {gap['paint_ms']:.2f}/{gap['paint_cpu_ms']:.2f}  "
            f"encode {gap['encode_ms']:.2f}/{gap['encode_cpu_ms']:.2f}"
        )
    return result


def mean_upload_bytes(rows, images, shared):
    """Mean bytes at shared poses, only for one complete transfer per fresh tick."""
    if any(r["resizes"] or r.get("uploads") != r["skies"] for r in rows):
        return None
    total = 0
    for key in shared:
        current = images[key]
        i = current["ticks"] - 1
        previous = rows[i-1] if i else None
        if current["uploads"] != (previous["uploads"] if previous else 0) + 1:
            return None
        total += current["upload_bytes"] - (previous["upload_bytes"] if previous else 0)
    return total / len(shared)


def unpaired_poses(number, own, other):
    """Separate different endpoints from holes inside the common time range."""
    other_times = {key[0] for key in other}
    last = max(other_times)
    groups = {}
    for pose, _, _ in sorted(own.keys() - other.keys()):
        if pose > last:
            reason = "past the other flight's last pose"
        elif pose in other_times:
            reason = "different pane size"
        else:
            reason = "skipped in the other flight"
        groups.setdefault(reason, []).append(pose)
    for reason, times in groups.items():
        examples = ", ".join(f"{us / 1e6:.3f}s" for us in times[:3])
        if len(times) > 3:
            examples += f" and {len(times) - 3} more"
        yield f"  Flight {number} only at {examples} ({reason})."


def compare_images(first, second, *, compare_bytes=False):
    """Ignore alternating Kitty IDs and join by pose and viewport, never by row number."""
    def images(rows):
        return {(r["pose_us"], r["width"], r["height"]): r for r in fresh_rows(rows)}

    a, b = images(first), images(second)
    shared = a.keys() & b.keys()
    if not shared:
        return "No shared camera poses at matching pane sizes."
    result = f"{len(shared)} shared poses."
    if not compare_bytes and all("png8_crc32" in rows[-1] for rows in (first, second)):
        different = [key for key in shared if a[key]["png8_crc32"] != b[key]["png8_crc32"]]
        result = f"PNG8 checksums matched at {len(shared) - len(different)}/{len(shared)} shared poses."
        if different:
            pose, width, height = min(different)
            result += f" First mismatch at camera time {pose / 1e6:.3f}s in {width}x{height}."

    lines = [f"{result} Unpaired images {len(a) - len(shared)} / {len(b) - len(shared)}."]
    if compare_bytes:
        size_a = mean_upload_bytes(first, a, shared)
        size_b = mean_upload_bytes(second, b, shared)
        if size_a is not None and size_b is not None:
            lines.append(f"Mean upload at shared poses {size_a / 1000:.2f} / {size_b / 1000:.2f} kB.")
    lines.extend(unpaired_poses(1, a, b))
    lines.extend(unpaired_poses(2, b, a))
    return "\n".join(lines)


def compare(reverse=False, scales=False, control=False, ipad=False):
    scale = IPAD_SCALE if ipad else PHONE_SCALE
    options = dict(crowd=0.5, palette="standard") if ipad else {}
    baseline = (scale, 0)
    other = (0.25, 0) if scales else (scale, 16 if ipad else 8)
    trials = [baseline, baseline if control else other]
    if reverse:
        trials.reverse()
    if ipad:
        print(f"iPad  scale={scale}  crowd=0.5  standard PNG8. Use an unmetered link.")
    print("Two 30-second flights. Press a key or click to stop the comparison.", flush=True)
    sizes = set()
    changes = 0
    reports = []
    traces = []
    for number, (scale, delay) in enumerate(trials, 1):
        rows = flight(scale, delay, **options)
        if not rows[-1]["limit_reached"]:
            for completed in reports:
                print(completed)
            print("Stopped before the timer. No further flights.")
            return
        sizes.update((r["width"], r["height"]) for r in rows)
        changes += rows[-1]["resizes"]
        if (control or ipad) and "png8_crc32" not in rows[-1]:
            raise ValueError("rebuild hubble-hd to compare PNG8 checksums")
        if "png8_crc32" in rows[-1] and any(r["png8_crc32"] < 0 for r in fresh_rows(rows)):
            raise ValueError("missing PNG8 checksum on a fresh image")
        reports.append(f"{number}. " + report(rows, scale, delay))
        traces.append(rows)

    print("Sender only. PNG8 at 30 Hz, seed 3. Pane pixels -> image pixels.")
    print("Delay then catch-up counts a gap of at least 41.667 ms followed by one of at most 25 ms.")
    print("\n".join(reports))
    print(compare_images(*traces, compare_bytes=scales))
    if changes or len(sizes) != 1:
        print(f"Pane changed ({changes} resizes, {len(sizes)} distinct sampled sizes). Treat the runs separately.")
    else:
        width, height = sizes.pop()
        print(f"Stable pane {width}x{height}. Short <½ period, late >50 ms.")


def mark_ipad():
    """Save only the sender trace. Screen recording is up to the viewer."""
    print("One 30-second iPad flight. P = pose. White clock = sender elapsed time.", flush=True)
    result = run_flight(IPAD_SCALE, 0, "png8", crowd=0.5, palette="standard", marked=True)
    rows = read_flight(result)
    # Keep each run separate and outside version control. Do no disk I/O during playback.
    with tempfile.NamedTemporaryFile(mode="w", dir=BINARY.parent.parent, prefix="ipad-",
                                     suffix=".csv", delete=False) as trace:
        trace.write(result.stderr)
    print(f"Saved sender trace in rust/target/{Path(trace.name).name}")
    if not rows[-1]["limit_reached"]:
        print("Stopped before the timer.")
    if len(fresh_rows(rows)) >= 2:
        print(report(rows, IPAD_SCALE, 0))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--scales", action="store_true",
                      help="compare 0.21875 then 0.25 at immediate placement instead of changing the delay")
    mode.add_argument("--control", action="store_true",
                      help="repeat 0.21875 with immediate placement and compare image checksums")
    mode.add_argument("--ipad", action="store_true",
                      help="compare immediate and 16 ms placement at 0.2925, standard PNG8 and crowd=0.5")
    mode.add_argument("--mark-ipad", action="store_true",
                      help="show one marked iPad flight and save its trace under rust/target (no screen capture)")
    parser.add_argument("--reverse", action="store_true", help="swap the order of the two flights")
    args = parser.parse_args()
    if args.control and args.reverse:
        parser.error("--control repeats the same settings in both flights")
    if args.mark_ipad and args.reverse:
        parser.error("--mark-ipad runs one flight")
    if not sys.stdin.isatty() or not sys.stdout.isatty():
        parser.error("run this in the terminal pane you want to watch")
    try:
        if args.mark_ipad:
            mark_ipad()
        else:
            compare(args.reverse, args.scales, args.control, args.ipad)
    except (OSError, ValueError, csv.Error, KeyError, TypeError) as error:
        parser.exit(1, f"Cannot compare placement. {error}\n")


if __name__ == "__main__":
    main()
