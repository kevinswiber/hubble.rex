#!/usr/bin/env python3
"""Fit an offline PNG8 remap on four larger frames from compare_tablet_focus."""
import argparse
from collections import Counter
from heapq import heappop, heappush
from pathlib import Path

from png8_reader import decode_png, field_palette


FIT_TICKS = (74, 390, 630, 771)


def fit(counts, colors=120):
    """Merge the least costly pair in RGB, holding black and highlights fixed."""
    raw = field_palette()
    groups = {}
    fixed = {}
    for i in range(256):
        rgb = tuple(raw[3*i:3*i+3])
        if sum(rgb) >= 576:
            fixed[i] = rgb
        else:
            groups[i] = rgb, max(1, counts[i]), (i,)
    if not len(fixed) < colors <= 256:
        raise ValueError("leave room for black and the protected highlights")

    # Each new group gets a new ID. Ignore stale pairs when they reach the
    # top of the heap. Original indices break ties deterministically.
    pairs = []

    def offer(a, b):
        rgb, m, left = groups[a]
        other, n, right = groups[b]
        weight = n if 0 in left else m if 0 in right else m*n/(m+n)
        distance = sum((x-y)**2 for x, y in zip(rgb, other))
        heappush(pairs, (weight * distance, a, b))

    for b in groups:
        for a in groups:
            if a < b:
                offer(a, b)
    for new_id in range(256, 512 - colors):
        while True:
            _, a, b = heappop(pairs)
            if a in groups and b in groups:
                break
        rgb, m, left = groups.pop(a)
        other, n, right = groups.pop(b)
        members = left + right
        center = (0, 0, 0) if 0 in members else tuple(
            (x*m + y*n) / (m+n) for x, y in zip(rgb, other)
        )
        groups[new_id] = center, m+n, members
        for k in groups:
            if k != new_id:
                offer(k, new_id)

    entries = [(min(ids), ids, center) for center, _, ids in groups.values()]
    entries.extend((i, (i,), rgb) for i, rgb in fixed.items())
    mapping = bytearray(256)
    palette = bytearray()
    for index, (_, ids, center) in enumerate(sorted(entries)):
        for i in ids:
            mapping[i] = index
        palette.extend(map(round, center))
    return bytes(mapping + palette)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frames", type=Path)
    parser.add_argument("output", type=Path, help="new file for HUBBLE_PROFILE_PALETTE")
    args = parser.parse_args()
    counts = Counter()
    for tick in FIT_TICKS:
        data = (args.frames / f"focus-{tick}-large.png").read_bytes()
        _, _, ids = decode_png(data, indexed=True, sizes={(333, 450)})
        counts.update(ids)
    remap = fit(counts)
    with args.output.open("xb") as dest:
        dest.write(remap)


if __name__ == "__main__":
    main()
