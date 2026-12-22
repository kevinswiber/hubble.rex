"""Decode Hubble PNGs and match indexed images to placements and trace entries."""

from functools import lru_cache
from pathlib import Path
import struct
import zlib

from flight_profile import fresh_rows


@lru_cache(maxsize=1)
def field_palette():
    return (Path(__file__).resolve().parents[1] / "rust/terminal/src/bin/hubble-hd/palette.rgb").read_bytes()


def compact_palette():
    raw = (Path(__file__).resolve().parents[1] / "rust/terminal/src/bin/hubble-hd/palette-compact.bin").read_bytes()
    if len(raw) != 256 + 120 * 3 or set(raw[:256]) != set(range(120)):
        raise ValueError("invalid compact palette")
    return raw[256:]


def gradient_palette():
    compact = compact_palette()
    extra = bytearray()
    for offset in range(0, len(compact), 3):
        color = compact[offset:offset+3]
        if 0 < sum(color) < 576:
            for change in (-4, 4):
                extra.extend(min(255, max(0, c + change)) for c in color)
    if len(extra) != 132 * 3:
        raise ValueError("expected two extra shades for each of 66 colors")
    return compact + extra


def decode_png(data, *, indexed, probe=False, sizes=None, expected_palette=None):
    """Read the same PNG layout from a decoded inline transfer or a shared mapping."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("invalid PNG signature")
    parts = []
    pos = 8
    tags = (b"IHDR", b"PLTE", b"IDAT", b"IEND") if indexed else (b"IHDR", b"IDAT", b"IEND")
    for tag in tags:
        if pos + 12 > len(data):
            raise ValueError(f"missing PNG {tag!r}")
        length, kind = struct.unpack_from(">I4s", data, pos)
        end = pos + 8 + length
        if kind != tag or end + 4 > len(data) or struct.unpack_from(">I", data, end)[0] != zlib.crc32(data[pos + 4:end]):
            raise ValueError(f"invalid PNG {tag!r}")
        parts.append(data[pos + 8:end])
        pos = end + 4
    if len(parts[0]) != 13 or parts[-1] or pos != len(data):
        raise ValueError("invalid PNG header or trailing data")
    width, height, depth, color, flags = struct.unpack(">IIBB3s", parts[0])
    size = (width, height)
    if not width or not height or depth != 8 or color not in ((3,) if indexed else (2, 6)) or flags != bytes(3):
        raise ValueError("unexpected PNG dimensions or format")
    if (probe and size != (1, 1)) or (not probe and sizes is not None and size not in sizes):
        raise ValueError(f"unexpected PNG sample dimensions {size}")
    palette = parts[1] if indexed else None
    if indexed:
        expected = field_palette() if expected_palette is None else expected_palette
        if probe:
            expected = bytes(3)
        if palette != expected or not 3 <= len(palette) <= 768 or len(palette) % 3:
            raise ValueError("unexpected PNG8 palette")

    stride = 1 + width * {2: 3, 3: 1, 6: 4}[color]
    decoded = stride * height
    decoder = zlib.decompressobj()
    rows = decoder.decompress(parts[-2], decoded + 1)
    if len(rows) != decoded or not decoder.eof or decoder.unused_data or decoder.unconsumed_tail:
        raise ValueError("incomplete or oversized PNG data")
    if rows[::stride] != (b"\x00" if indexed else b"\x01") * height:
        raise ValueError("unexpected PNG scanline filter")
    if probe and (color != (3 if indexed else 2) or any(rows[1:])):
        raise ValueError("expected a black PNG probe")
    indices = b"".join(rows[i+1:i+stride] for i in range(0, len(rows), stride)) if indexed else None
    if indexed and len(palette) < 768 and max(indices) >= len(palette) // 3:
        raise ValueError("index outside PNG8 palette")
    return size, palette, indices


def marker_green(palette, indices):
    """decode_png already checked the indices. bytes.translate needs all 256 slots."""
    return indices.translate(palette[1::3].ljust(256, b"\0"))


class IndexedImages:
    def __init__(self):
        self.pending = {}
        self.placed = []
        self.palettes = set()

    def upload(self, image, size, palette, indices):
        self.palettes.add(palette)
        header = struct.pack(">II", *size) + palette
        crc = zlib.crc32(indices, zlib.crc32(header))
        self.pending[image] = size, crc
        return crc

    def bind(self, name, image):
        # Shared mappings are read live. The later PTY replay reuses Kitty
        # image IDs, so keep each upload under its unique name until then.
        self.pending[image] = self.pending.pop(name)
        return self.pending[image][0]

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
