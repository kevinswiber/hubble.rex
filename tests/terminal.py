#!/usr/bin/env python3
"""Run hubble-hd.lua in a pty that plays the terminal, and check what it sends.

    python3 tests/terminal.py                      # eight seconds, then a key
    python3 tests/terminal.py --seconds 30 seed=7  # longer, with settings for the saver
    python3 tests/terminal.py --seconds 20 --read-mbps 16 --stats --check-motion fps=24 scale=0.5 detail=0 mbps=8
    python3 tests/terminal.py --no-graphics        # a terminal that can't show images
    python3 tests/terminal.py --seconds 60 --stats --pane 320x80x8x18 seed=3  # what it costs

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

LAYERS = {1: "deep", 2: "middle", 3: "near", 4: "pass", 5: "veil", 6: "through", 9: "stars"}
GRAPHICS = re.compile(rb"\x1b_G([^;\x1b]*)(?:;([^\x1b]*))?\x1b\\")
FRAME_END = b"\x1b[?2026l"
LEFT_ALTERNATE_SCREEN = b"\x1b[?1049l"

parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
parser.add_argument("--seconds", type=float, default=8, help="how long to let it draw before the key")
parser.add_argument("--luajit", default="luajit", help="the LuaJIT to run it with")
parser.add_argument("--no-graphics", action="store_true", help="play a terminal that can't show images")
parser.add_argument("--pane", default="108x31x27x55", help="COLUMNSxROWSxCELL_WIDTHxCELL_HEIGHT, in cells and pixels")
parser.add_argument("--stats", action="store_true", help="also say what it cost: processor, memory, and what it sent")
parser.add_argument("--read-mbps", type=float, help="slow the PTY reader to roughly this many megabits per second")
parser.add_argument("--resize", help="change to COLUMNSxROWS after the first frame, keeping cell size and aspect")
parser.add_argument("--check-motion", action="store_true", help="require a moving crop and a replacement near image")
parser.add_argument("settings", nargs="*", help="settings for the saver, such as seed=7")
options = parser.parse_args()
settings = dict(word.split("=", 1) for word in options.settings if "=" in word)
fps = min(60, max(1, int(float(settings.get("fps", 60)))))
mbps = float(settings.get("mbps", 0))
if options.read_mbps is not None and not 1 <= options.read_mbps:
    parser.error("--read-mbps must be at least 1")
trusted = float(settings.get("trust", 0)) > 0
COLUMNS, ROWS, CELL_WIDTH, CELL_HEIGHT = (int(number) for number in options.pane.split("x"))
script = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "hubble-hd.lua")

resize = None
if options.resize:
    cols, rows = map(int, options.resize.split("x"))
    if cols == COLUMNS or rows * COLUMNS != ROWS * cols:
        parser.error("--resize must change size and keep the same aspect ratio")
    resize = struct.pack("HHHH", rows, cols, cols * CELL_WIDTH, rows * CELL_HEIGHT)

child, terminal = pty.fork()
if child == 0:
    time.sleep(0.2)  # Until the size below is set.
    os.execvp(options.luajit, [options.luajit, script, *options.settings])
size = struct.pack("HHHH", ROWS, COLUMNS, COLUMNS * CELL_WIDTH, ROWS * CELL_HEIGHT)
fcntl.ioctl(terminal, termios.TIOCSWINSZ, size)

output, frames = bytearray(), []
started, answered, key_at, closed_at = time.monotonic(), False, None, None
next_read = started
while time.monotonic() - started < options.seconds + 6:
    if select.select([terminal], [], [], 0.02)[0]:
        if options.read_mbps and (answered or trusted):
            time.sleep(max(0, next_read - time.monotonic()))
        try:
            data = os.read(terminal, 8192 if options.read_mbps else 1 << 20)
        except OSError:
            data = b""
        if not data:
            closed_at = time.monotonic()
            break
        if options.read_mbps and (answered or trusted):
            next_read = max(next_read, time.monotonic() - 0.01) + 8 * len(data) / (options.read_mbps * 1e6)
        # The end of a frame can come in two parts.
        frames += [time.monotonic()] * (bytes(output[1 - len(FRAME_END) :]) + data).count(FRAME_END)
        output += data
        if resize and frames:
            fcntl.ioctl(terminal, termios.TIOCSWINSZ, resize)
            resize = None
        if not trusted and not answered and b"\x1b[c" in output:
            # It asks whether an image would load, then what kind of terminal this is. One that has
            # no graphics answers only the second.
            answered = True
            os.write(terminal, (b"" if options.no_graphics else b"\x1b_Gi=31;OK\x1b\\") + b"\x1b[?62;22c")
    if key_at is None and time.monotonic() - started > options.seconds:
        key_at = time.monotonic()
        os.write(terminal, b"q")
if closed_at is None:
    os.kill(child, 15)
_, status, usage = os.wait4(child, 0)
status, ended = os.waitstatus_to_exitcode(status), time.monotonic()
output = bytes(output)
problems = []

if options.no_graphics:
    if status != 1 or b"doesn't say that it can show images" not in output:
        problems.append(f"expected it to say why and leave with status 1, got status {status}: {output[-200:]!r}")
    if GRAPHICS.search(output.replace(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\", b"")):
        problems.append("it sent images to a terminal that can't show them")
else:
    images, placements, upload, uploads = {}, {}, None, 0
    first_end = output.find(FRAME_END)
    replacements = largest = puts = 0
    moved = resized = False
    sent, layers = {}, {}  # The bytes of each image that isn't placed yet, and what each layer got.

    def finish(keys, chunks):
        """An upload's last part has come: the image is as large as it says, and is kept."""
        pixels = base64.b64decode(b"".join(chunks), validate=True)
        if keys.get("o") == "z":
            pixels = zlib.decompress(pixels)
        width, height = int(keys["s"]), int(keys["v"])
        if len(pixels) != width * height * int(keys["f"]) // 8:
            problems.append(f"image {keys} came as {len(pixels)} bytes")
        images[int(keys["i"])] = (width, height)
        sent[int(keys["i"])] = sum(len(chunk) for chunk in chunks)

    for command in GRAPHICS.finditer(output):
        keys = dict(pair.split("=") for pair in command[1].decode().split(","))
        action = keys.get("a")
        if command[2] and len(command[2]) > 4096:
            problems.append("Kitty chunk over 4096 bytes")
        if upload is not None:
            if set(keys) - {"m", "q"}:
                problems.append(f"a command came in the middle of an upload: {keys}")
            upload[1].append(command[2] or b"")
        elif action == "t":
            begin = command.start()
            upload, uploads = (keys, [command[2] or b""]), uploads + 1
        elif action == "p":
            puts += 1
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
            previous = placements.get((image, keys["p"]))
            if "c" in keys:
                if options.resize and (int(keys["c"]), int(keys["r"])) == (cols, rows):
                    resized = True
                if previous and any(previous[name] != keys[name] for name in "xywh"):
                    moved = True
            placements[(image, keys["p"])] = keys
            if image in sent:
                layer = layers.setdefault(int(keys.get("z", 0)), [0, 0])
                layer[0], layer[1] = layer[0] + 1, layer[1] + sent.pop(image)
        elif action == "d" and keys["d"] == "I":
            images.pop(int(keys["i"]), None)
            placements = {key: value for key, value in placements.items() if key[0] != int(keys["i"])}
        elif action == "d" and keys["d"] == "i":
            placements.pop((int(keys["i"]), keys["p"]), None)
        elif action == "d" and keys["d"] == "A":
            images, placements = {}, {}
        if upload is not None and keys.get("m", "0") == "0":
            finish(*upload)
            if begin > first_end:
                size = command.end() - begin
                replacements += size
                largest = max(largest, size)
            upload = None

    if upload is not None:
        problems.append("incomplete image")
    expected = {1, 2, 3}
    if float(settings.get("through", 1)) > 0:
        expected.update((4, 5, 6))
    if frames and not expected <= layers.keys():
        problems.append("missing a sheet")
    if options.check_motion and (not moved or layers.get(3, [0])[0] < 2):
        problems.append("expected both crop motion and a replacement near sheet")
    if options.resize and not resized:
        problems.append("no placement at the new size")
    if not frames:
        problems.append(f"it drew nothing: {output[-200:]!r}")
    else:
        seconds = frames[-1] - frames[0]
        rate = (len(frames) - 1) / seconds if seconds else 0
        print(f"{len(frames)} frames, {rate:.1f} a second, {uploads} images sent, {puts} placements")
        if len(frames) > fps * seconds + 3:
            problems.append(f"exceeded {fps} fps")
        if mbps > 0 and closed_at:
            # Each image buys a delay before the next. Allow one whole image in flight.
            budget = max(1, mbps) * 1e6 / 8 * (closed_at - frames[0])
            if replacements > budget + largest:
                problems.append(f"replacement uploads exceed {mbps:g} Mbps plus one image")
    if frames and options.stats:
        # The child waited 0.2 s before it started.
        ran, first = (closed_at or ended) - started - 0.2, frames[0] - started - 0.2
        waits = [later - earlier for earlier, later in zip(frames, frames[1:])]
        threshold = 1.5 / fps
        late = sum(wait > threshold for wait in waits)
        processor = usage.ru_utime + usage.ru_stime
        memory = usage.ru_maxrss / (1 << 20 if sys.platform == "darwin" else 1 << 10)
        megabytes = len(output) / 1e6
        print(f"pane {COLUMNS * CELL_WIDTH}x{ROWS * CELL_HEIGHT}, first frame after {first:.2f} s")
        print(f"longest wait for a frame {max(waits, default=0) * 1000:.0f} ms, "
              f"{late} waits of over {threshold * 1000:.1f} ms")
        print(f"processor {processor:.1f} s, {100 * processor / ran:.0f}% of a core, memory {memory:.0f} MB at most")
        print(f"sent {megabytes:.0f} MB, {megabytes / ran:.2f} MB a second")
        print(f"replacement uploads {replacements / 1e6:.2f} MB, largest {largest / 1e6:.3f} MB")
        for z, (count, size) in sorted(layers.items()):
            print(f"  {LAYERS.get(z, z)}: {count} images, {size / 1e6:.1f} MB")
    if closed_at is None:
        problems.append("it was still running six seconds after the key")
    elif key_at is None:
        problems.append(f"exited before the key with status {status}: {output[-200:]!r}")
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
