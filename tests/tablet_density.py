#!/usr/bin/env python3
"""Compare fixed backgrounds using the compare_tablet_density test output."""
import argparse
import base64
import csv
import json
from pathlib import Path
import struct
import zlib

from png8_reader import decode_png


SIZE = (291, 394)
DENSITIES = (100, 75, 50)
SLOTS = (74, 180, 390, 490, 630, 705, 771, 840)
WINDOWS = ((0, 898), (0, 300), (300, 600), (600, 898), (690, 810))
ALLOWANCE = 15_000_000 // (8 * 30)
COUNTS = ("rgb_white", "png8_white", "png8_black")
HEADER = ("camera_tick", "crowd_pct", "png8_crc32", "inline_bytes", *COUNTS)


def read_report(lines):
    # cargo test prints a preamble and a verdict around the CSV.
    for line in lines:
        if line.strip() == ",".join(HEADER):
            break
    else:
        raise ValueError("missing density report header")
    rows = {pct: [] for pct in DENSITIES}
    for line in lines:
        if not line[:1].isdigit():
            break
        fields = line.strip().split(",")
        if len(fields) != len(HEADER):
            raise ValueError("malformed density report row")
        row = dict(zip(HEADER, map(int, fields)))
        pct = row["crowd_pct"]
        if pct not in rows or row["camera_tick"] != len(rows[pct]):
            raise ValueError("unexpected density or out-of-order camera tick")
        pixels = SIZE[0] * SIZE[1]
        if (row["inline_bytes"] <= 0 or any(not 0 <= row[key] <= pixels for key in COUNTS)
                or row["png8_white"] + row["png8_black"] > pixels):
            raise ValueError("invalid upload or pixel counts")
        rows[pct].append(row)
    if any(len(group) != 898 for group in rows.values()):
        raise ValueError("expected 898 camera ticks per density")
    return rows


def image(frames, row):
    path = frames / f"sky-{row['camera_tick']}-{row['crowd_pct']}.png"
    png = path.read_bytes()
    size, palette, indices = decode_png(png, indexed=True, sizes={SIZE})
    checksum = zlib.crc32(struct.pack(">II", *size) + palette + indices)
    if checksum != row["png8_crc32"]:
        raise ValueError(f"{path} does not match the report")
    return "data:image/png;base64," + base64.b64encode(png).decode("ascii")


def summarize(rows, output):
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(("start_tick", "end_exclusive", "crowd_pct", "images",
                     "inline_bytes", "fit_62500", *COUNTS))
    for start, end in WINDOWS:
        for pct, group in rows.items():
            sample = group[start:end]
            sizes = [r["inline_bytes"] for r in sample]
            writer.writerow((start, end, pct, len(sample), sum(sizes),
                             sum(n <= ALLOWANCE for n in sizes),
                             *(sum(r[key] for r in sample) for key in COUNTS)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frames", type=Path, help="HUBBLE_PROFILE_FRAMES directory")
    parser.add_argument("report", type=Path, help="stdout from the Rust test")
    parser.add_argument("output", type=Path, help="new directory for the page and CSV")
    args = parser.parse_args()
    with args.report.open(encoding="utf-8") as report:
        rows = read_report(report)
    skies = [
        [dict(group[slot], src=image(args.frames, group[slot])) for group in rows.values()]
        for slot in SLOTS
    ]
    page = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    page = page.replace("@skies@", json.dumps(skies, separators=(",", ":")))
    args.output.mkdir()
    (args.output / "density.html").write_text(page, encoding="utf-8")
    with (args.output / "density.csv").open("w", newline="", encoding="utf-8") as output:
        summarize(rows, output)


if __name__ == "__main__":
    main()
