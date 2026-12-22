"""Read only the local Kitty transfers produced by the Rust PTY test."""

import _posixshmem as shm
import base64
import mmap
import os
import re
import time
import zlib


class Reader:
    def __init__(self, behavior, *, compressed=False, check_marks=False, area_samples=None):
        if not __debug__:
            raise RuntimeError("shared memory checks require Python assertions")
        self.behavior = behavior
        self.compressed = compressed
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
            keys = dict(pair.split("=") for pair in command[1].decode().split(","))
            if keys["a"] not in ("t", "q") or keys.get("i") == "31":
                continue
            assert keys["t"] == "s" and keys["f"] == "24"
            assert keys.get("o") == ("z" if self.compressed else None)
            name = base64.b64decode(command[2], validate=True).decode("ascii")
            assert re.fullmatch(r"/kgp-[0-9a-f]{24}", name)
            assert name not in self.frames and self.held is None
            query = keys["a"] == "q"
            count = int(keys["S"])
            width, height = int(keys["s"]), int(keys["v"])
            decoded = 3 * width * height
            assert count > 0 and (self.compressed or count == decoded)
            if query:
                assert self.query is None and keys["i"] == "33" and decoded == 3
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
                        self.bytes += count
            finally:
                os.close(fd)
            if not query and self.behavior in ("stall", "wake", "hangup"):
                self.held = name
            else:
                if self.behavior == "delay" and len(self.frames) == 2:
                    time.sleep(0.09)
                shm.shm_unlink(name)

    def check_exit(self):
        assert self.query
        if self.behavior in ("stall", "wake", "hangup"):
            assert len(self.frames) == 1
        if self.held:
            try:
                fd = shm.shm_open(self.held, os.O_RDONLY, 0)
            except FileNotFoundError:
                return
            os.close(fd)
            shm.shm_unlink(self.held)
            raise AssertionError("saver left a shared object after exit")
