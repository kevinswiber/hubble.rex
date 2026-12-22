"""Check decoded PNG8 uploads against the images placed in the test terminal."""

import struct
import zlib

from flight_profile import fresh_rows


class IndexedImages:
    def __init__(self):
        self.pending = {}
        self.placed = []
        self.palettes = set()

    def upload(self, image, size, palette, indices):
        self.palettes.add(palette)
        header = struct.pack(">II", *size) + palette
        self.pending[image] = size, zlib.crc32(indices, zlib.crc32(header))

    def delete(self, image):
        self.pending.pop(image, None)

    def place(self, image):
        self.placed.append(self.pending.pop(image))

    def check_motion(self):
        # A cancelled upload and a resolution change are insufficient.
        if len(self.palettes) != 1:
            raise ValueError("expected a fixed PNG8 palette")
        first = {}
        for size, crc in self.placed:
            if first.setdefault(size, crc) != crc:
                return
        raise ValueError("expected different placed images at the same size")

    def check_trace(self, rows):
        if "png8_crc32" not in rows[-1]:
            raise ValueError("rebuild hubble-hd to check PNG8 checksums")
        if [r["png8_crc32"] for r in fresh_rows(rows)] != [crc for _, crc in self.placed]:
            raise ValueError("PNG8 checksums differ between fresh trace entries and decoded images")
