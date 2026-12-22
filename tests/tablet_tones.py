#!/usr/bin/env python3
"""Check compare_tones output, summarize the measurements and build a blind comparison."""
import argparse
import csv
from pathlib import Path

from png8_reader import compact_palette, field_palette, gradient_palette
from tablet_density import WINDOWS
from tablet_focus import page, photo


HEADER = "seed,tick,variant,crc,bytes,rgb_sq,edges,jumps,change_sq"
PHOTOS = (74, 180, 230, 390, 490, 630, 771, 840)
SPARSE = (74, 180, 210, 222, 240, 390, 490, 630, 705, 771, 840)
CASES = {"large": ("standard", field_palette), "compact": ("compact", compact_palette),
         "gradient": ("gradient", gradient_palette)}


def read_report(lines):
    if not any(line.strip() == HEADER for line in lines):
        raise ValueError("missing tone report header")
    groups = {}
    for seed, starts in ((3, range(0, 898, 10)), (391, SPARSE)):
        ticks = range(898) if seed == 3 else [t+d for t in starts for d in (0, 1)]
        for tick in ticks:
            edges = None
            for name in CASES:
                values = next(lines, "").strip().split(",")
                if len(values) != 9 or values[:3] != [str(seed), str(tick), name]:
                    raise ValueError(f"expected seed {seed}, tick {tick}, {name}")
                row = {k: int(v) for k, v in zip(HEADER.split(",")[3:], values[3:]) if v}
                second = tick - 1 in starts
                if (row.get("bytes", 0) <= 0 or "crc" not in row or min(row.values()) < 0
                        or any((k in row) != (tick in starts or second) for k in ("rgb_sq", "edges", "jumps"))
                        or ("change_sq" in row) != second):
                    raise ValueError("missing or misplaced measurements")
                if "edges" in row:
                    if row["jumps"] > row["edges"] or edges not in (None, row["edges"]):
                        raise ValueError("mismatched source edge counts")
                    edges = row["edges"]
                groups.setdefault((seed, name), {})[tick] = row
    if any(line[:1].isdigit() for line in lines):
        raise ValueError("unexpected extra tone rows")
    return groups


def summarize(groups, dest):
    writer = csv.writer(dest, lineterminator="\n")
    writer.writerow(("seed", "variant", "start_tick", "end_exclusive", "images", "inline_bytes",
                     "peak_30_bytes", "peak_start_tick", "samples", "pairs", "rgb_sq", "edges", "jumps", "change_sq"))
    for (seed, name), data in groups.items():
        for start, end in (WINDOWS if seed == 3 else [(0, 898)]):
            window = [r for t, r in data.items() if start <= t < end]
            sizes = [r["bytes"] for r in window]
            rolling = [sum(sizes[i:i+30]) for i in range(len(sizes)-29)] if seed == 3 else []
            peak = max(rolling) if rolling else None
            writer.writerow((seed, name, start, end, len(window), sum(sizes), peak,
                             start + rolling.index(peak) if rolling else None,
                             sum("edges" in r for r in window), sum("change_sq" in r for r in window),
                             *(sum(r.get(k, 0) for r in window) for k in ("rgb_sq", "edges", "jumps", "change_sq"))))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("frames", "report", "output"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    with args.report.open() as lines:
        groups = read_report(lines)
    views = []
    for tick in PHOTOS:
        images = []
        for name, (label, colors) in CASES.items():
            row = groups[3, name][tick]
            png = (args.frames / f"tone-{tick}-{name}.png").read_bytes()
            frame, _ = photo(png, (333, 450), colors(), row["crc"], row["bytes"], 0.25, label)
            images.append(frame)
        views.append(dict(tick=tick, images=images))
    args.output.mkdir()
    html = page(views, title="Which glow looks smoother?", start=2,
                tip="Look for bands above the bright galaxy on the left in view 3. "
                    "All three images use the same resolution.")
    (args.output / "tones.html").write_text(html, encoding="utf-8")
    with (args.output / "tones.csv").open("w", newline="") as dest:
        summarize(groups, dest)


if __name__ == "__main__":
    main()
