"""Read only the local Kitty transfers produced by the Rust PTY test."""

import _posixshmem as shm
import base64
import mmap
import os
import re
import time
import zlib

from png8_reader import decode_png, marker_green


class Reader:
    def __init__(self, behavior, *, compressed=False, check_marks=False, area_samples=None,
                 indexed_images=None, png_sizes=None):
        if not __debug__:
            raise RuntimeError("shared memory checks require Python assertions")
        self.behavior = behavior
        self.compressed = compressed
        self.indexed_images = indexed_images
        self.png_sizes = png_sizes
        if indexed_images is not None:
            assert png_sizes and not compressed and area_samples is None
        self.offset = 0
        self.query = None
        self.held = None
        self.frames = {}
        self.area_samples = area_samples
        self.marks = {} if check_marks else None
        self.bytes = 0

    def receive(self, output, graphics):
        # Consume complete commands before the saver can send a second name.
        for command in graphics.finditer(output, self.offset):
            self.offset = command.end()
            controls = command[1].decode().split(",")
            keys = dict(pair.split("=") for pair in controls)
            if keys["a"] not in ("t", "q") or (keys["a"] == "q" and keys.get("i") == "31"):
                continue
            query = keys["a"] == "q"
            count = int(keys["S"])
            assert keys["t"] == "s" and 0 < count <= 0xffffffff
            if self.indexed_images is not None:
                # The PNG header supplies the raster size. No raw dimensions,
                # outer zlib stream, offset or continuation are allowed.
                assert len(controls) == 6 and set(keys) == {"a", "i", "t", "S", "f", "q"}
                assert keys["f"] == "100" and keys["q"] == ("0" if query else "2")
                assert 0 < int(keys["i"]) <= 0xffffffff
            else:
                assert keys["f"] == "24" and keys.get("o") == ("z" if self.compressed else None)
                width, height = int(keys["s"]), int(keys["v"])
                decoded = 3 * width * height
                assert self.compressed or count == decoded
                assert not query or decoded == 3
            name = base64.b64decode(command[2], validate=True).decode("ascii")
            assert re.fullmatch(r"/kgp-[0-9a-f]{24}", name)
            assert name not in self.frames and self.held is None
            if query:
                assert self.query is None and keys["i"] == "33"
                self.query = name
                if self.behavior in ("reject", "false-ok"):
                    self.held = name
                    continue
            else:
                assert self.query and name != self.query and keys["q"] == "2"
            fd = shm.shm_open(name, os.O_RDONLY, 0)
            try:
                stat = os.fstat(fd)
                # Darwin rounds the size up to a page.
                assert stat.st_uid == os.getuid() and stat.st_mode & 0o777 == 0o600
                assert stat.st_size >= count
                with mmap.mmap(fd, count, access=mmap.ACCESS_READ) as view:
                    if self.indexed_images is not None:
                        size, palette, indices = decode_png(view, indexed=True, probe=query, sizes=self.png_sizes)
                        if not query:
                            self.frames[name] = self.indexed_images.upload(name, size, palette, indices)
                            if self.marks is not None:
                                self.marks[name] = marker_green(palette, indices)
                    else:
                        pixels = view
                        if self.compressed:
                            decoder = zlib.decompressobj()
                            pixels = decoder.decompress(view, decoded + 1)
                            assert len(pixels) == decoded and decoder.eof
                            assert not decoder.unused_data and not decoder.unconsumed_tail
                        if query:
                            assert pixels[:] == bytes(3)
                        else:
                            self.frames[name] = zlib.crc32(pixels)
                            if self.area_samples is not None:
                                self.area_samples.upload(width, height, pixels)
                            if self.marks is not None:
                                self.marks[name] = pixels[1:decoded:3]
            finally:
                os.close(fd)
            if not query:
                self.bytes += count
            if not query and self.behavior in ("stall", "wake", "hangup"):
                self.held = name
            else:
                # A busy terminal takes the image late. A pause is longer than
                # the saver allows an untested reader for its first image.
                if self.behavior in ("delay", "pause") and len(self.frames) == 2:
                    time.sleep(0.09 if self.behavior == "delay" else 1.2)
                shm.shm_unlink(name)

    def check_exit(self):
        assert self.query
        if self.behavior in ("stall", "wake", "hangup"):
            assert len(self.frames) == 1
        if self.behavior == "pause":
            assert len(self.frames) > 2, "reader never received a fresh image after the pause"
        if self.held:
            try:
                fd = shm.shm_open(self.held, os.O_RDONLY, 0)
            except FileNotFoundError:
                return
            os.close(fd)
            shm.shm_unlink(self.held)
            raise AssertionError("saver left a shared object after exit")
