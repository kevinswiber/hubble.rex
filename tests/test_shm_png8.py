"""Exercise the PTY reader offline with synthetic PNGs and no named objects."""

import base64
from contextlib import nullcontext
from importlib.util import find_spec
import re
import struct
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch
import zlib

from png8_reader import IndexedImages, decode_png, field_palette

if find_spec("_posixshmem"):
    from shm_reader import Reader


GRAPHICS = re.compile(rb"\x1b_G([^;]+);([^\x1b]*)\x1b\\")


def png(rows, *, size=(2, 2), palette=None, tail=b"", color=3):
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBB3s", *size, 8, color, bytes(3))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"PLTE", field_palette() if palette is None else palette)
            + chunk(b"IDAT", zlib.compress(rows) + tail) + chunk(b"IEND", b""))


def command(name, size, *, query=False):
    action, image, quiet = ("q", 33, 0) if query else ("t", 2, 2)
    header = f"\x1b_Ga={action},i={image},t=s,S={size},f=100,q={quiet};"
    return header.encode() + base64.b64encode(name.encode()) + b"\x1b\\"


class SharedPNG8(unittest.TestCase):
    def test_only_the_probe_accepts_one_black_entry(self):
        probe = png(bytes(2), size=(1, 1), palette=bytes(3))
        self.assertEqual(decode_png(probe, indexed=True, probe=True), ((1, 1), bytes(3), bytes(1)))
        with self.assertRaisesRegex(ValueError, "palette"):
            decode_png(probe, indexed=True)
        for data in (png(bytes(2), size=(1, 1)), png(b"\0\1", size=(1, 1), palette=bytes(3))):
            with self.assertRaises(ValueError):
                decode_png(data, indexed=True, probe=True)

    def test_corrupt_rasters_are_rejected_before_placement(self):
        valid = png(bytes(6))
        for payload in (
            valid[:-1], valid + b"x", valid[:-1] + bytes([valid[-1] ^ 1]),
            png(bytes(6), color=2), png(bytes(6), palette=bytes(768)),
            png(bytes(6), tail=zlib.compress(b"extra")),
            png(bytes(5)), png(bytes(7)), png(b"\1" + bytes(5)),
            png(bytes(6), size=(1, 3)),
        ):
            with self.assertRaises(ValueError):
                decode_png(payload, indexed=True, sizes={(2, 2)})

    @unittest.skipUnless(find_spec("_posixshmem"), "requires POSIX shared memory")
    def test_no_raw_dimensions_or_compression_on_the_shared_command(self):
        query = command("/kgp-" + "0"*24, 100, query=True)
        for key in (b"s=1", b"v=1", b"o=z", b"m=0", b"q=0"):
            reader = Reader(None, indexed_images=IndexedImages(), png_sizes={(2, 2)})
            with self.assertRaises(AssertionError):
                reader.receive(query.replace(b";", b"," + key + b";"), GRAPHICS)

    @unittest.skipUnless(find_spec("_posixshmem"), "requires POSIX shared memory")
    def test_split_names_and_reused_image_ids_preserve_fresh_checksums(self):
        names = [f"/kgp-{i:024x}" for i in range(4)]
        payloads = [png(bytes(2), size=(1, 1), palette=bytes(3))]
        payloads += [png(bytes([0, i, 0, 0, 0, i])) for i in (1, 2, 3)]
        objects = dict(zip(names, payloads))
        # Simulate Darwin's padded mapping and unlink immediately after the read.
        fake_os = SimpleNamespace(O_RDONLY=0, getuid=lambda: 2, close=lambda fd: None,
                                  fstat=lambda fd: SimpleNamespace(st_uid=2, st_mode=0o600, st_size=4096))
        fake_memory = SimpleNamespace(ACCESS_READ=1, mmap=lambda fd, n, access: nullcontext(objects[fd][:n]))
        fake_shm = SimpleNamespace(shm_open=lambda name, *_: name, shm_unlink=objects.pop)
        clock = Mock()
        images = IndexedImages()
        reader = Reader("delay", indexed_images=images, png_sizes={(2, 2)}, check_marks=True)
        output = b""
        with patch.multiple("shm_reader", os=fake_os, mmap=fake_memory, shm=fake_shm, time=clock):
            for i, (name, data) in enumerate(zip(names, payloads)):
                output += command(name, len(data), query=i == 0)
                reader.receive(output[:-1], GRAPHICS)
                self.assertIn(name, objects)
                reader.receive(output, GRAPHICS)
                self.assertNotIn(name, objects)
            reader.check_exit()
        clock.sleep.assert_called_once_with(0.09)
        self.assertEqual(reader.bytes, sum(map(len, payloads[1:])))
        self.assertEqual(reader.marks[names[1]], bytes([255, 0, 0, 255]))
        images.bind(names[1], 2)
        images.delete(2)
        rows = []
        for i in (2, 3):
            self.assertEqual(images.bind(names[i], 2), (2, 2))
            images.place(2)
            crc = zlib.crc32(struct.pack(">II", 2, 2) + field_palette() + bytes([i, 0, 0, i]))
            rows.append(dict(skies=i-1, elapsed_us=1000*i, png8_crc32=crc))
        images.check_motion()
        images.check_trace(rows)
        self.assertFalse(images.pending)


if __name__ == "__main__":
    unittest.main()
