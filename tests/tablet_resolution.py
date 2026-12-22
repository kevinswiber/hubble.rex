#!/usr/bin/env python3
"""Compare tablet sampling density at fixed palette, camera positions and crowd."""
import argparse
import csv
from pathlib import Path

from flight_profile import field_raster
from png8_reader import field_palette
from tablet_density import WINDOWS
from tablet_focus import page, photo
from tablet_tones import PHOTOS

HEADER = "camera_tick,scale,width,height,png8_crc32,inline_bytes"
SIZES = {s: field_raster(1600, 2160, s) for s in (0.21875, 0.25, 0.2925)}
LARGER = {s: field_raster(1600, 2160, s) for s in (0.2925, 0.333, 0.375)}


def read_report(lines, sizes=SIZES):
    if not any(line.strip() == HEADER for line in lines):
        raise ValueError("missing resolution header")
    groups = {s: [] for s in sizes}
    for tick in range(898):
        for scale, (w, h) in sizes.items():
            values = next(lines, "").strip().split(",")
            if len(values) != 6 or values[:4] != [str(tick), str(scale), str(w), str(h)]:
                raise ValueError(f"expected tick {tick} and scale {scale} at {w} × {h}")
            crc, length = map(int, values[4:])
            if not 0 <= crc <= 0xffffffff or length <= 0:
                raise ValueError("invalid checksum or upload length")
            groups[scale].append((crc, length))
    if any(line[:1].isdigit() for line in lines):
        raise ValueError("unexpected extra resolution rows")
    return groups


def summarize(groups, dest):
    writer = csv.writer(dest, lineterminator="\n")
    writer.writerow(("start_tick", "end_exclusive", "scale", "width", "height",
                     "inline_bytes", "peak_30_bytes", "peak_start_tick"))
    for start, end in WINDOWS:
        for scale, rows in groups.items():
            sizes = [n for _, n in rows[start:end]]
            rolling = [sum(sizes[i:i + 30]) for i in range(len(sizes) - 29)]
            peak = max(rolling)
            writer.writerow((start, end, scale, *field_raster(1600, 2160, scale),
                             sum(sizes), peak, start + rolling.index(peak)))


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
        for scale, size in SIZES.items():
            crc, length = groups[scale][tick]
            png = (args.frames / f"resolution-{tick}-{size[0]}.png").read_bytes()
            frame, _ = photo(png, size, field_palette(), crc, length, scale, "standard")
            images.append(frame)
        views.append(dict(tick=tick, images=images))
    html = page(views, title="How much detail can you see?", start=2,
                tip="Compare the small stars at normal size first. Only the resolution changes. "
                    "All three use the standard palette and half the distant galaxies.")
    args.output.mkdir()
    (args.output / "resolution.html").write_text(html, encoding="utf-8")
    with (args.output / "resolution.csv").open("w", newline="") as dest:
        summarize(groups, dest)


if __name__ == "__main__":
    main()
