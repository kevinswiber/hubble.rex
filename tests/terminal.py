#!/usr/bin/env python3
"""Run hubble-hd.lua in a pty that plays the terminal, and check what it sends.

    python3 tests/terminal.py                      # eight seconds, then a key
    python3 tests/terminal.py --seconds 30 seed=7  # longer, with settings for the saver
    python3 tests/terminal.py --no-graphics        # a terminal that can't show images

The pty answers the saver's questions as a terminal with the Kitty graphics protocol would. Every
graphics command is then checked against a model of that terminal: an image is whole before it is
placed, and a placement shows a part of its image that exists. The saver has to draw, end on a
key with status 0, and leave the terminal as it found it. For macOS and Linux.
"""

import argparse
import base64
import fcntl
import os
import pty
import re
import select
import struct
import sys
import termios
import time
import zlib

COLUMNS, ROWS, CELL_WIDTH, CELL_HEIGHT = 108, 31, 27, 55
GRAPHICS = re.compile(rb"\x1b_G([^;\x1b]*)(?:;([^\x1b]*))?\x1b\\")
FRAME_END = b"\x1b[?2026l"
LEFT_ALTERNATE_SCREEN = b"\x1b[?1049l"

parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
parser.add_argument("--seconds", type=float, default=8, help="how long to let it draw before the key")
parser.add_argument("--luajit", default="luajit", help="the LuaJIT to run it with")
parser.add_argument("--no-graphics", action="store_true", help="play a terminal that can't show images")
parser.add_argument("settings", nargs="*", help="settings for the saver, such as seed=7")
options = parser.parse_args()
script = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "hubble-hd.lua")

child, terminal = pty.fork()
if child == 0:
    time.sleep(0.2)  # Until the size below is set.
    os.execvp(options.luajit, [options.luajit, script, *options.settings])
size = struct.pack("HHHH", ROWS, COLUMNS, COLUMNS * CELL_WIDTH, ROWS * CELL_HEIGHT)
fcntl.ioctl(terminal, termios.TIOCSWINSZ, size)

output, frames = bytearray(), []
started, answered, key_at, closed_at = time.time(), False, None, None
while time.time() - started < options.seconds + 6:
    if select.select([terminal], [], [], 0.02)[0]:
        try:
            data = os.read(terminal, 1 << 20)
        except OSError:
            data = b""
        if not data:
            closed_at = time.time()
            break
        output += data
        frames += [time.time()] * data.count(FRAME_END)
        if not answered and b"\x1b[c" in output:
            # It asks whether an image would load, then what kind of terminal this is. One that has
            # no graphics answers only the second.
            answered = True
            os.write(terminal, (b"" if options.no_graphics else b"\x1b_Gi=31;OK\x1b\\") + b"\x1b[?62;22c")
    if key_at is None and time.time() - started > options.seconds:
        key_at = time.time()
        os.write(terminal, b"q")
if closed_at is None:
    os.kill(child, 15)
status = os.waitstatus_to_exitcode(os.waitpid(child, 0)[1])
output = bytes(output)
problems = []

if options.no_graphics:
    if status != 1 or b"doesn't say that it can show images" not in output:
        problems.append(f"expected it to say why and leave with status 1, got status {status}: {output[-200:]!r}")
    if GRAPHICS.search(output.replace(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\", b"")):
        problems.append("it sent images to a terminal that can't show them")
else:
    images, placements, upload, uploads = {}, {}, None, 0

    def finish(keys, chunks):
        """An upload's last part has come: the image is as large as it says, and is kept."""
        pixels = base64.b64decode(b"".join(chunks), validate=True)
        if keys.get("o") == "z":
            pixels = zlib.decompress(pixels)
        width, height = int(keys["s"]), int(keys["v"])
        if len(pixels) != width * height * int(keys["f"]) // 8:
            problems.append(f"image {keys} came as {len(pixels)} bytes")
        images[int(keys["i"])] = (width, height)

    for command in GRAPHICS.finditer(output):
        keys = dict(pair.split("=") for pair in command[1].decode().split(","))
        action = keys.get("a")
        if upload is not None:
            if set(keys) - {"m", "q"}:
                problems.append(f"a command came in the middle of an upload: {keys}")
            upload[1].append(command[2] or b"")
        elif action == "t":
            upload, uploads = (keys, [command[2] or b""]), uploads + 1
        elif action == "p":
            image = int(keys["i"])
            if image not in images:
                problems.append(f"a placement of image {image}, which isn't there")
                continue
            width, height = images[image]
            x, y, w, h = (int(keys[name]) for name in "xywh")
            if x < 0 or y < 0 or w < 1 or h < 1 or x + w > width or y + h > height:
                problems.append(f"a placement shows {keys}, outside its image of {width}x{height}")
            for name, cell in (("X", CELL_WIDTH), ("Y", CELL_HEIGHT)):
                if name in keys and not 0 <= int(keys[name]) < cell:
                    problems.append(f"a placement is offset by more than a cell: {keys}")
            placements[(image, keys["p"])] = keys
        elif action == "d" and keys["d"] == "I":
            images.pop(int(keys["i"]), None)
            placements = {key: value for key, value in placements.items() if key[0] != int(keys["i"])}
        elif action == "d" and keys["d"] == "i":
            placements.pop((int(keys["i"]), keys["p"]), None)
        elif action == "d" and keys["d"] == "A":
            images, placements = {}, {}
        if upload is not None and keys.get("m", "0") == "0":
            finish(*upload)
            upload = None

    if not frames:
        problems.append(f"it drew nothing: {output[-200:]!r}")
    else:
        seconds = frames[-1] - frames[0]
        print(f"{len(frames)} frames, {(len(frames) - 1) / seconds:.1f} a second, {uploads} images sent")
    if closed_at is None:
        problems.append("it was still running six seconds after the key")
    elif status != 0:
        problems.append(f"it left with status {status}")
    elif LEFT_ALTERNATE_SCREEN not in output[-200:]:
        problems.append("it didn't put the terminal back")
    else:
        print(f"closed {closed_at - key_at:.2f} s after the key")

for problem in problems[:10]:
    print("FAIL", problem, file=sys.stderr)
if problems:
    sys.exit(1)
print("PASS terminal" + (": no graphics" if options.no_graphics else ""))
