#!/usr/bin/env python3
"""Build the preloaded motion comparison from replay_tablet_motion PNGs."""
import argparse
import gzip
from pathlib import Path

from png8_reader import decode_png


def pack(source, output, name, start):
    """Store a single RGB palette, then the change in indices from the previous image."""
    path = output / f"{name}.bin"
    previous = 0
    with path.open("xb") as raw, gzip.GzipFile(
        filename="", mode="wb", fileobj=raw, compresslevel=1, mtime=0
    ) as bundle:
        for n in range(start, start + 360):
            png = (source / f"tablet-{n:04}.png").read_bytes()
            _, palette, indices = decode_png(png, indexed=True, sizes={(333, 450)})
            if n == start:
                # decode_png checks the fixed field palette on every image.
                bundle.write(palette)
                (output / f"{name}.png").write_bytes(png)
            # XOR the whole frame at once. The first image is relative to black.
            current = int.from_bytes(indices, "little")
            bundle.write((current ^ previous).to_bytes(len(indices), "little"))
            previous = current
    return path.stat().st_size


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frames", type=Path, help="HUBBLE_PROFILE_FRAMES directory")
    parser.add_argument("output", type=Path, help="new directory for the static page")
    args = parser.parse_args()
    page = Path(__file__).with_suffix(".html").read_text(encoding="utf-8")
    args.output.mkdir()
    for name, start in (("opening", 120), ("middle", 720)):
        count = pack(args.frames, args.output, name, start)
        page = page.replace(f"@{name}_mb@", f"{count / 1e6:.1f}")
        print(f"{name} {count} bytes")
    (args.output / "index.html").write_text(page, encoding="utf-8")


if __name__ == "__main__":
    main()
