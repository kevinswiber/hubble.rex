"""Measure the cost in pixels of replacing exact RGB rectangles after a PTY run."""

import csv
import zlib


def changed_area(before, after, width, height):
    """Count a pixel once if any channel changed. Clip tiles at the raster edge."""
    if width <= 0 or height <= 0 or len(before) != len(after) or len(before) != width * height * 3:
        raise ValueError("expected two equally sized RGB images")
    left, top, right, bottom = width, height, -1, -1
    changed = 0
    tiles = set()
    for pos in range(0, len(before), 3):
        if before[pos:pos+3] == after[pos:pos+3]:
            continue
        y, x = divmod(pos // 3, width)
        changed += 1
        left, right = min(left, x), max(right, x)
        top, bottom = min(top, y), max(bottom, y)
        tiles.add((x // 4, y // 4))
    box = (right - left + 1) * (bottom - top + 1) if changed else 0
    counts = dict(changed_px=changed, box_px=box)
    for side in (4, 8, 16, 32, 64):
        counts[f"tiles_{side}"] = len(tiles)
        counts[f"area_{side}"] = sum(min(side, width - side*x) * min(side, height - side*y)
                                     for x, y in tiles)
        tiles = {(x // 2, y // 2) for x, y in tiles}
    return counts


class AreaSamples:
    # Read just two consecutive uploads out of each group. Do the expensive
    # pixel comparisons only after the saver has exited and the trace passed.
    stride = 60

    def __init__(self):
        self.frames = []
        self.uploads = 0

    def upload(self, width, height, rgb):
        if self.uploads % self.stride < 2:
            self.frames.append((width, height, rgb[:]))
        self.uploads += 1

    def pairs(self, slots):
        if self.uploads != len(slots) or self.uploads < 2:
            raise ValueError("need at least two uploads and one camera slot per upload")
        for pair, i in enumerate(range(0, self.uploads - 1, self.stride)):
            if slots[i+1] != slots[i] + 1:
                raise ValueError(f"camera skipped a step between uploads {i} and {i+1}")
            w, h, before = self.frames[2*pair]
            w2, h2, after = self.frames[2*pair+1]
            if (w, h) != (w2, h2):
                raise ValueError("image size changed between uploads")
            yield dict(upload_index=i, slot=slots[i], next_slot=slots[i+1], width=w, height=h,
                       rgb_crc32=f"{zlib.crc32(before):08x}", next_rgb_crc32=f"{zlib.crc32(after):08x}",
                       **changed_area(before, after, w, h))

    def write(self, path, slots):
        rows = list(self.pairs(slots))
        with open(path, "x", newline="") as out:
            writer = csv.DictWriter(out, fieldnames=rows[0], lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)
        print(f"measured changed area for {len(rows)} adjacent RGB pairs")
