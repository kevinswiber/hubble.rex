#!/usr/bin/env python3
"""Check both tablet trials, summarize them and make a self-contained comparison."""
import argparse
import base64
import csv
import json
from pathlib import Path
import struct
import zlib

from png8_reader import decode_png, field_palette
from tablet_density import SLOTS, WINDOWS


HEADER = "camera_tick,variant,png8_crc32,inline_bytes,white,edge_sq,image_sq,step_sq"
METRICS = ("edge_sq", "image_sq", "step_sq")


def report(path, variants):
    groups = {name: [] for name in variants}
    with path.open() as lines:
        if not any(line.strip() == HEADER for line in lines):
            raise ValueError("missing focus header")
        for line in lines:
            if not line[:1].isdigit():
                break
            fields = line.strip().split(",")
            if len(fields) != 8 or fields[1] not in groups:
                raise ValueError("unexpected focus row")
            tick = int(fields[0])
            group = groups[fields[1]]
            row = {k: int(v) for k, v in zip(HEADER.split(","), fields) if k != "variant" and v}
            if tick != len(group) or row["inline_bytes"] <= 0:
                raise ValueError("invalid camera tick or length")
            if any((key in row) != (tick % 10 == 1) for key in METRICS):
                raise ValueError("missing or misplaced image pair")
            group.append(row)
    if any(len(rows) != 898 for rows in groups.values()):
        raise ValueError("incomplete focus trial")
    return groups


def summarize(groups, dest):
    writer = csv.writer(dest, lineterminator="\n")
    writer.writerow(("start_tick", "end_exclusive", "variant", "inline_bytes", "max_bytes",
                     "peak_30_bytes", "peak_start_tick", "png8_white", "pairs", *METRICS))
    for start, end in WINDOWS:
        for name, rows in groups.items():
            window = rows[start:end]
            sizes = [r["inline_bytes"] for r in window]
            rolling = [sum(sizes[i:i+30]) for i in range(len(sizes)-29)]
            peak = max(rolling)
            pairs = [r for r in window if "edge_sq" in r]
            writer.writerow((start, end, name, sum(sizes), max(sizes), peak,
                             start + rolling.index(peak), sum(r["white"] for r in window),
                             len(pairs), *(sum(r[k] for r in pairs) for k in METRICS)))


def photo(png, size, colors, checksum, length, scale, palette):
    _, _, ids = decode_png(png, indexed=True, sizes={size}, expected_palette=colors)
    if zlib.crc32(struct.pack(">II", *size) + colors + ids) != checksum:
        raise ValueError("PNG8 does not match the rendered pixels")
    return dict(width=size[0], height=size[1], colors=len(colors)//3, bytes=length,
                scale=scale, palette=palette, src=base64.b64encode(png).decode("ascii")), ids


def view(groups, tick, frames, trial, remap):
    result = []
    for name, size in (("base", (291, 394)), ("large", (333, 450)), ("compact", (333, 450))):
        row = groups[name][tick]
        compact = name == "compact"
        folder = trial if compact else frames
        png = (folder / f"focus-{tick}-{name}.png").read_bytes()
        colors = remap[256:] if compact else field_palette()
        frame, ids = photo(png, size, colors, row["png8_crc32"], row["inline_bytes"],
                           0.21875 if name == "base" else 0.25, "compact" if compact else "standard")
        if name == "large":
            expected = ids.translate(remap[:256])
        if compact and ids != expected:
            raise ValueError(f"wrong remap at {tick}")
        result.append(frame)
    return dict(tick=tick, images=result)


def page(views, *, tones=False):
    html = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    title = "Which glow looks smoother?" if tones else "Which stars look clearer?"
    tip = ("Look for bands above the bright galaxy on the left in view 3. "
           "All three images use the same resolution." if tones else
           "Look for small points of light and bands in the bright galaxies.")
    return (html.replace("@title@", title).replace("@tip@", tip)
            .replace("@pose@", "2" if tones else "0")
            .replace("@views@", json.dumps(views, separators=(",", ":"))))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("frames", "report", "trial_frames", "trial_report", "remap", "output"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    groups = report(args.report, ("base", "narrow", "lift", "large"))
    trial = report(args.trial_report, ("large", "compact"))
    if groups["large"] != trial["large"]:
        raise ValueError("reference images or measurements changed between trials")
    groups["compact"] = trial["compact"]
    remap = args.remap.read_bytes()
    if len(remap) != 256 + 120 * 3 or set(remap[:256]) != set(range(120)):
        raise ValueError("expected the 120-color map")
    views = [view(groups, t, args.frames, args.trial_frames, remap) for t in SLOTS]
    args.output.mkdir()
    (args.output / "focus.html").write_text(page(views), encoding="utf-8")
    with (args.output / "focus.csv").open("w", newline="") as dest:
        summarize(groups, dest)


if __name__ == "__main__":
    main()
