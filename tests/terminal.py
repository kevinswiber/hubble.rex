#!/usr/bin/env python3
"""Run Hubble HD in a pty that plays the terminal, and check what it sends.

    python3 tests/terminal.py                      # eight seconds, then a key
    python3 tests/terminal.py --seconds 30 seed=7  # longer, with settings for the saver
    python3 tests/terminal.py --seconds 20 --read-mbps 16 --stats --check-motion --frame-edits fps=24 scale=0.5 detail=0 mbps=8
    python3 tests/terminal.py --no-graphics        # a terminal that can't show images
    python3 tests/terminal.py --seconds 60 --stats --pane 320x80x8x18 seed=3  # what it costs
    python3 tests/terminal.py --rust --seconds 2 --pane 120x32x8x16 --check-motion mode=dense
    python3 tests/terminal.py --rust --stats --expect-timer --pane 128x36x8x16 mode=filtered format=auto seconds=1
    python3 tests/terminal.py --rust --stats --check-motion --pane 128x36x8x16 scene=field
    python3 tests/terminal.py --rust --timing-only --pane 320x80x8x18 mode=filtered

The pty answers the saver's questions as a terminal with the Kitty graphics protocol would. Every
graphics command is then checked against a model of that terminal: an image is whole before it is
placed, and a placement shows a part of its image that exists. The saver has to draw, end on a
key or its own timer with status 0, and leave the terminal as it found it. For macOS and Linux.
Use --timing-only for a lower-overhead Rust measurement after the payload checks pass.
"""

import argparse
import base64
import bisect
import fcntl
import os
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time
import zlib

from flight_profile import field_raster
from png8_reader import IndexedImages, compact_palette, decode_png, gradient_palette, marker_green

LAYERS = {1: "deep", 2: "middle", 3: "near", 4: "pass", 5: "veil", 6: "through", 9: "stars"}
GRAPHICS = re.compile(rb"\x1b_G([^;\x1b]*)(?:;([^\x1b]*))?\x1b\\")
FRAME_END = b"\x1b[?2026l"
LEFT_ALTERNATE_SCREEN = b"\x1b[?1049l"
# Both savers enable click reporting, hide the cursor and enter the alternate screen.
RESTORED = (b"\x1b[?1000l", b"\x1b[?1006l", b"\x1b[?25h", LEFT_ALTERNATE_SCREEN)
TAIL_SIZE = 2048  # Screen restoration plus the full --stats line.


def check_gaps(fields, composite, shared, fps):
    """Check sender counters without treating PTY timestamps as send times."""
    def check_rate(prefix, count):
        late, gt25 = int(fields[prefix + "_late"]), int(fields[prefix + "_gt25"])
        longest = float(fields[prefix + "_max_ms"])
        threshold = 1500 / fps
        if not 0 <= late <= gt25 <= max(0, count - 1) or (fps == 60 and late != gt25):
            raise ValueError(f"{prefix} long gaps disagree with the target rate")
        # The exit report rounds the longest interval to 0.001 ms.
        if (late and longest < threshold - 0.0005) or (not late and longest > threshold + 0.0005):
            raise ValueError(f"{prefix} late count disagrees with the longest interval")

    batches, ticks = int(fields["batches"]), int(fields["ticks"])
    check_rate("sender", batches)
    start = int(fields["first_batch_tick"])
    empty = ticks - batches - max(start - 1, 0)
    gap_empty, gap_waits = int(fields["gap_empty_ticks"]), int(fields["gap_shm_waits"])
    waits, resizes = int(fields["shm_waits"]), int(fields["resizes"])
    # The first upload can be invalidated by a resize before its placement.
    # A wait for that image counts in the total but in no completed interval.
    if not (0 <= gap_waits <= gap_empty <= empty and gap_waits <= waits <= ticks - batches):
        raise ValueError("empty ticks and shared image waits disagree")
    if waits and not shared:
        raise ValueError("shared image waits without shared transfers")
    if not (0 <= int(fields["gap_resizes"]) <= resizes
            and 0 <= int(fields["gap_expired"]) <= int(fields["expired_ticks"])):
        raise ValueError("sender gap counters outside run totals")
    end, span = float(fields["gap_end_ms"]), float(fields["sender_max_ms"])
    work, write = float(fields["gap_work_ms"]), float(fields["gap_write_ms"])
    following = fields["gap_next_ms"]
    if not 0 <= write <= work <= span or not write <= float(fields["max_write_ms"]) + 0.051:
        raise ValueError("ending tick or its transfer exceeds the reported sender gap or write maximum")
    if following != "none":
        delay = float(following)
        if batches < 3 or not 0 <= delay <= span or not end + delay <= float(fields["elapsed_ms"]) + 0.1:
            raise ValueError("invalid interval after the longest sender gap")
    if batches < 2:
        if end or gap_empty or int(fields["gap_resizes"]) or int(fields["gap_expired"]):
            raise ValueError("reported a sender interval without two batches")
    # Startup and total elapsed time are rounded to tenths of a millisecond.
    elif not float(fields["first_batch_ms"]) + span - 0.1 <= end <= float(fields["elapsed_ms"]) + 0.1:
        raise ValueError("longest gap falls outside the sender run")
    if not composite:
        if "fresh_hz" in fields:
            raise ValueError("reported composite timing in a retained mode")
        return
    fresh = int(fields["skies"])
    check_rate("fresh", fresh)
    if not 0 <= int(fields["fresh_resize_gt25"]) <= min(resizes, int(fields["fresh_gt25"])):
        raise ValueError("invalid count of long intervals spanning a resize")
    if not 0 <= int(fields["fresh_resize_late"]) <= min(int(fields["fresh_resize_gt25"]), int(fields["fresh_late"])):
        raise ValueError("invalid count of late composites spanning a resize")
    last, changes = float(fields["fresh_gap_end_ms"]), int(fields["fresh_gap_resizes"])
    if not 0 <= changes <= resizes or (fresh < 2 and (last or changes)):
        raise ValueError("invalid longest fresh gap")
    earliest = float(fields["first_batch_ms"]) + float(fields["fresh_max_ms"]) - 0.1
    if fresh >= 2 and not earliest <= last <= float(fields["elapsed_ms"]) + 0.1:
        raise ValueError("longest fresh gap falls outside the sender run")
    if fresh == batches:
        match = all(fields["fresh_" + k] == fields["sender_" + k] for k in ("hz", "max_ms", "gt25", "late"))
        if not match or last != end or changes != int(fields["gap_resizes"]):
            raise ValueError("timing disagrees on a run with a new composite in every batch")


def report_window(start, end, times, counts, origin):
    """Compare the first and last batch completions in [start, end)."""
    first = bisect.bisect_left(times, origin + start)
    last = bisect.bisect_left(times, origin + end) - 1
    label = f"{start:g}–{end:g} s"
    if last <= first or times[first] == times[last]:
        print(f"{label}: too few distinct batch times to measure")
        return
    duration = times[last] - times[first]
    rate = (last - first) / duration
    traffic = (counts[last] - counts[first]) / 1e6 / duration
    print(f"{label}: {rate:.2f} updates/s, {traffic:.2f} MB/s")


parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
parser.add_argument("--seconds", type=float, default=8, help="how long to let it draw before the key")
parser.add_argument("--expect-timer", action="store_true", help="require a timed Rust exit before the key")
parser.add_argument("--luajit", default="luajit", help="the LuaJIT to run it with")
parser.add_argument("--rust", action="store_true", help="run the standalone Rust release build")
parser.add_argument("--click", action="store_true", help="dismiss with a mouse click instead of q")
parser.add_argument("--signal", choices=("HUP", "INT", "TERM"), help="dismiss Rust with a signal instead of q")
parser.add_argument("--no-graphics", action="store_true", help="play a terminal that can't show images")
parser.add_argument("--no-png", action="store_true", help="accept raw RGB but reject the PNG query")
parser.add_argument("--shm-reader", choices=("reject", "false-ok", "delay", "pause", "stall", "wake", "hangup"),
                    help="simulate a local reader failing a query, delaying a frame or holding it until timeout or wake")
parser.add_argument("--pane", default="108x31x27x55", help="COLUMNSxROWSxCELL_WIDTHxCELL_HEIGHT, in cells and pixels")
parser.add_argument("--stats", action="store_true", help="also say what it cost: processor, memory, and what it sent")
parser.add_argument("--timing-only", action="store_true", help="measure Rust output without storing or decoding images")
parser.add_argument("--check-trace", action="store_true", help="verify a short Rust CPU trace against the actual transfers")
parser.add_argument("--save-trace", metavar="PATH", help="keep the --check-trace CSV in a new file")
parser.add_argument("--sample-areas", metavar="PATH",
                    help="compare the first two RGB images per 60 uploads in memory and save area counts to a new CSV")
parser.add_argument("--check-marks", metavar="POSE_WATCH", help="verify marked shared RGB or PNG8 images with the offline reader")
parser.add_argument("--expect-rate-changes", type=int, help="check the number of adaptive rate transitions in a trace")
parser.add_argument("--expect-crowd-changes", type=int, help="check the number of density transitions in a trace")
parser.add_argument("--window", type=float, nargs=2, action="append", default=[], metavar=("START", "END"),
                    help="also report rates between these seconds with --timing-only (repeatable)")
parser.add_argument("--read-mbps", type=float, help="slow the PTY reader to roughly this many megabits per second")
parser.add_argument("--resume-after", type=float, help="remove the reader limit after this many seconds")
parser.add_argument("--resize", help="change to COLUMNSxROWS after the first frame (Rust field allows a new aspect)")
parser.add_argument("--resize-in-flight", action="store_true", help="resize during the first Rust upload")
parser.add_argument("--resize-before-place", action="store_true", help="resize during the first PNG8 placement wait")
parser.add_argument("--check-motion", action="store_true", help="require a moving crop and a replacement near image")
parser.add_argument("--frame-edits", action="store_true", help="support and require a replacement using Kitty frame edits")
parser.add_argument("settings", nargs="*", help="settings for the saver, such as seed=7")
options = parser.parse_args()
if options.rust:
    # Crossterm also enables drag, all-motion and RXVT mouse reports.
    RESTORED += (b"\x1b[?1002l", b"\x1b[?1003l", b"\x1b[?1015l")
settings = dict(word.split("=", 1) for word in options.settings if "=" in word)
fps = min(60, max(1, int(float(settings.get("fps", 60)))))
mbps = float(settings.get("mbps", 0))
place_ms = int(settings.get("place_ms", 0))
if options.save_trace and not options.check_trace:
    parser.error("--save-trace requires --check-trace")
if options.read_mbps is not None and not 1 <= options.read_mbps:
    parser.error("--read-mbps must be at least 1")
if options.resume_after is not None and (not options.read_mbps or not 0 < options.resume_after < options.seconds):
    parser.error("--resume-after requires --read-mbps and a time inside the run")
trusted = float(settings.get("trust", 0)) > 0
# Separate expected probes from the format of the actual uploads. A rejected
# probe must be cleaned up even when the rest of the flight uses another path.
field = options.rust and settings.get("scene") == "field"
composite = settings.get("mode", "filtered" if field else "dense") == "filtered"
requested = settings.get("format", "auto" if field else "zlib") if options.rust else None
auto = requested == "auto"
shared_png = requested == "shm-png8"
if shared_png and (not composite or trusted or mbps or place_ms):
    parser.error("format=shm-png8 requires mode=filtered, trust=0, mbps=0 and place_ms=0")
negotiate = auto and composite and not trusted and not options.no_graphics
probe_shm = ((requested in ("shm", "shm-zlib", "shm-png8") and not options.no_graphics) or
             (negotiate and not mbps and sys.platform in ("darwin", "linux")))
refused = options.shm_reader in ("reject", "false-ok")
shared = probe_shm and not refused
indexed = requested == "png8" or shared_png
palette_name = settings.get("palette", "standard") if requested == "png8" else "standard"
expected_palette = {"compact": compact_palette, "gradient": gradient_palette}.get(palette_name)
expected_palette = expected_palette() if expected_palette else None
indexed_images = IndexedImages() if indexed and (shared_png or options.check_trace or options.check_motion) else None
areas = None
if options.sample_areas is not None:
    from frame_areas import AreaSamples
    if not (field and composite and shared and not indexed and options.check_trace and options.expect_timer) or (
            options.shm_reader or options.check_marks or options.resize or mbps or settings.get("adaptive", "0") != "0"):
        parser.error("--sample-areas needs --check-trace, --expect-timer and an unpaced, fixed, unmarked Filtered field on shared RGB")
    path = options.sample_areas
    if os.path.lexists(path) or (options.save_trace and os.path.realpath(path) == os.path.realpath(options.save_trace)):
        parser.error("--sample-areas needs a new file separate from --save-trace")
    areas = AreaSamples()
if options.check_marks and (not options.check_trace or not composite or mbps or not (shared or indexed)
                            or options.seconds > 2):
    parser.error("--check-marks requires --check-trace, unpaced Filtered, shared RGB or PNG8 and --seconds <= 2")
if options.check_marks and options.check_motion:
    parser.error("check motion separately because the mark itself changes the pixels")
probe_png = ((requested in ("png", "png8") and not trusted and not options.no_graphics) or
             (negotiate and not shared))
png = indexed or requested == "png" or (probe_png and not options.no_png)
shm_error = options.shm_reader == "stall" or (refused and not auto)
png_error = options.no_png and not auto
if options.signal and (not options.rust or options.click or options.shm_reader == "hangup"
                       or options.expect_timer or options.no_graphics or shm_error or png_error):
    parser.error("--signal requires a successful Rust flight with no other dismissal")
if options.shm_reader and not probe_shm:
    parser.error("--shm-reader requires a shared memory probe")
if probe_shm:
    from shm_reader import Reader
    if options.timing_only or options.resize_in_flight or trusted or options.frame_edits:
        parser.error("shared memory requires normal payload checks without row edits or split uploads")
    if shm_error and options.check_trace:
        parser.error("failed runs have no trace")
if options.no_png and (not probe_png or options.timing_only):
    parser.error("--no-png requires a PNG probe")
if options.check_trace and (not options.rust or options.no_graphics or png_error or options.timing_only
                            or options.stats or options.seconds * fps >= 3600):
    parser.error("--check-trace requires a short --rust payload check without --stats")
adaptive = settings.get("adaptive", "0")
if options.expect_rate_changes is not None and (not options.check_trace or adaptive not in ("1", "crowd")
                                                or options.expect_rate_changes < 0):
    parser.error("--expect-rate-changes needs --check-trace, adaptation and a nonnegative count")
if options.expect_crowd_changes is not None and (not options.check_trace or adaptive != "crowd"
                                                 or options.expect_crowd_changes < 0):
    parser.error("--expect-crowd-changes needs --check-trace, adaptive=crowd and a nonnegative count")
if options.window and (not options.timing_only or any(not 0 <= a < b <= options.seconds for a, b in options.window)):
    parser.error("--window needs --timing-only and 0 <= START < END <= --seconds")
COLUMNS, ROWS, CELL_WIDTH, CELL_HEIGHT = (int(number) for number in options.pane.split("x"))
script = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "hubble-hd.lua")
if options.resize_in_flight and not (options.rust and options.resize):
    parser.error("--resize-in-flight requires --rust and --resize")
if options.resize_before_place and not (options.resize and options.check_trace and indexed and place_ms
                                        and not options.resize_in_flight):
    parser.error("--resize-before-place needs --resize, --check-trace, format=png8 and place_ms > 0")
if options.timing_only:
    if not options.rust or options.no_graphics or options.check_motion or options.resize:
        parser.error("--timing-only requires --rust and cannot check motion, resize or missing graphics")
    options.stats = True
if options.expect_timer and not (options.rust and (options.stats or options.check_trace)
                                 and not (options.no_graphics or png_error or shm_error)
                                 and 0 < float(settings.get("seconds", 0)) < options.seconds):
    parser.error("--expect-timer needs --rust with --stats or --check-trace, a successful run and seconds= below --seconds")
program = [options.luajit, script, *options.settings]
if options.rust:
    program = [os.path.join(os.path.dirname(script), "rust/target/release/hubble-hd"), *options.settings]
    if options.check_marks:
        program.append("--mark-poses")
    if options.stats:
        program.append("--stats")

resize = None
if options.resize:
    cols, rows = map(int, options.resize.split("x"))
    if min(cols, rows) <= 0 or (cols, rows) == (COLUMNS, ROWS):
        parser.error("--resize must change to a positive size")
    if not field and rows * COLUMNS != ROWS * cols:
        parser.error("only the Rust field accepts a change in aspect ratio in this test")
    resize = struct.pack("HHHH", rows, cols, cols * CELL_WIDTH, rows * CELL_HEIGHT)

if probe_shm:
    png_sizes = None
    if shared_png:
        scale = float(settings.get("scale", 0.375 if field else 0.5))
        png_sizes = {field_raster(COLUMNS * CELL_WIDTH, ROWS * CELL_HEIGHT, scale)}
        if resize:
            png_sizes.add(field_raster(cols * CELL_WIDTH, rows * CELL_HEIGHT, scale))
    reader = Reader(options.shm_reader, compressed=requested == "shm-zlib",
                    check_marks=bool(options.check_marks), area_samples=areas,
                    indexed_images=indexed_images, png_sizes=png_sizes)

trace = None
if options.check_trace:
    try:
        trace = open(options.save_trace, "x+") if options.save_trace else tempfile.TemporaryFile(mode="w+")
    except OSError as error:
        parser.error(str(error))
child, terminal = pty.fork()
if child == 0:
    if trace:
        os.dup2(trace.fileno(), 2)
        program.append("--trace")
    time.sleep(0.2)  # Until the size below is set.
    os.execvp(program[0], program)
size = struct.pack("HHHH", ROWS, COLUMNS, COLUMNS * CELL_WIDTH, ROWS * CELL_HEIGHT)
fcntl.ioctl(terminal, termios.TIOCSWINSZ, size)

output, frames, frame_bytes = bytearray(), [], []
started, answered, key_at, closed_at = time.monotonic(), False, None, None
next_read = started
probe_start = 0
received = 0
measuring = started + 0.2  # Discount the child's sleep.
while time.monotonic() - started < options.seconds + 6:
    if options.resume_after is not None and time.monotonic() - measuring >= options.resume_after:
        options.read_mbps = None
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
        received += len(data)
        if options.read_mbps and (answered or trusted):
            next_read = max(next_read, time.monotonic() - 0.01) + 8 * len(data) / (options.read_mbps * 1e6)
        # The end of a frame can come in two parts.
        now = time.monotonic()
        completed = (bytes(output[1 - len(FRAME_END) :]) + data).count(FRAME_END)
        if completed:
            frames += [now] * completed
            if options.window:
                frame_bytes += [received] * completed
        query = not trusted and not frames and b"\x1b[c" in bytes(output[-2:]) + data
        output += data
        if probe_shm and (shared or not reader.query):
            reader.receive(output, GRAPHICS)
        if resize and options.resize_before_place:
            # Wait for the final chunk, then give the writer time to enter
            # its input poll. The trace below checks that we hit the wait.
            if re.search(rb"q=2,m=0;[^\x1b]*\x1b\\", output):
                time.sleep(place_ms / 2000)
                fcntl.ioctl(terminal, termios.TIOCSWINSZ, resize)
                resize = None
        elif resize and (b"\x1b_Ga=t,t=d" in output if options.resize_in_flight else frames):
            fcntl.ioctl(terminal, termios.TIOCSWINSZ, resize)
            resize = None
        if query:
            # A terminal may accept the base image but ignore the edit entirely.
            probe = output[probe_start:]
            probe_start = len(output)
            reply = b""
            if not answered:
                answered = True
                if options.timing_only:
                    measuring = time.monotonic()
                if not options.no_graphics:
                    reply = b"\x1b_Gi=31;OK\x1b\\"
            elif b"\x1b_Ga=t,i=1," in probe:
                reply = b"\x1b_Gi=1;OK\x1b\\"
            elif b"\x1b_Gi=32,a=q,t=d,f=100;" in probe and not options.no_png:
                reply = b"\x1b_Gi=32;OK\x1b\\"
            elif probe_shm and b"\x1b_Ga=q,i=33,t=s," in probe and options.shm_reader != "reject":
                reply = b"\x1b_Gi=33;OK\x1b\\"
            elif b"\x1b_Ga=f,i=1," in probe and options.frame_edits:
                reply = b"\x1b_Gi=1,r=1;OK\x1b\\"
            os.write(terminal, reply + b"\x1b[?62;22c")
        if options.timing_only and len(output) > TAIL_SIZE:
            # Keep split terminators and the final counters across read boundaries.
            probe_start = max(0, probe_start - (len(output) - TAIL_SIZE))
            del output[:-TAIL_SIZE]
    if key_at is None and time.monotonic() - (measuring if options.timing_only else started) > options.seconds:
        key_at = time.monotonic()
        if options.shm_reader == "hangup":
            os.kill(child, signal.SIGHUP)
        elif options.signal:
            os.kill(child, getattr(signal, "SIG" + options.signal))
        else:
            os.write(terminal, b"\x1b[<0;1;1M" if options.click else b"q")
if closed_at is None:
    os.kill(child, 15)
_, status, usage = os.wait4(child, 0)
status, ended = os.waitstatus_to_exitcode(status), time.monotonic()
output = bytes(output)
problems = []
expected_counts = dict(batches=len(frames))

if probe_shm:
    reader.check_exit()
if (auto or indexed or probe_shm) and not options.timing_only:
    expected = [] if trusted else [31]
    if probe_shm:
        expected.append(33)
    if probe_png:
        expected.append(32)
    queries = [int(re.search(rb"\bi=(\d+)", m[1])[1]) for m in GRAPHICS.finditer(output) if b"a=q" in m[1]]
    if queries != expected:
        problems.append(f"expected queries {expected}, got {queries}")
    if probe_png:
        for m in GRAPHICS.finditer(output):
            if b"i=32," in m[1] and b"a=q" in m[1]:
                query = base64.b64decode(m[2], validate=True)
                decode_png(query, indexed=indexed, probe=True)
if shm_error:
    stall = options.shm_reader == "stall"
    reason = b"did not release shared image" if stall else b"no Kitty shared memory confirmation"
    if status != 1 or reason not in output or not all(mode in output for mode in RESTORED):
        problems.append("failed to exit and restore the screen after a shared memory error")
    if len(frames) != int(stall) or (stall and b"a=d,d=I,i=2," not in output):
        problems.append("unexpected placement or missing image deletion on a stalled transfer")
    if not stall and any(b"a=q" not in cmd[1] for cmd in GRAPHICS.finditer(output)):
        problems.append("sent an image despite a failed shared memory query")
elif png_error:
    if status != 1 or b"no Kitty PNG reply" not in output or not all(mode in output for mode in RESTORED):
        problems.append("failed to exit and restore the screen on a rejected PNG query")
    if any(b"a=q" not in cmd[1] for cmd in GRAPHICS.finditer(output)):
        problems.append("sent an image despite a failed PNG query")
elif options.no_graphics:
    reason = b"no Kitty graphics reply" if options.rust else b"doesn't say that it can show images"
    if status != 1 or reason not in output:
        problems.append(f"expected it to say why and leave with status 1, got status {status}: {output[-200:]!r}")
    if GRAPHICS.search(output.replace(b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\", b"")):
        problems.append("it sent images to a terminal that can't show them")
elif not options.timing_only:
    images, placements, upload, uploads = {}, {}, None, 0
    first_end = output.find(FRAME_END)
    replacements = largest = puts = 0
    edits = edited_images = 0
    resize_aborted = False
    partial_bases = transmitted = 0
    rows_edited = {}
    needs_edits = set()
    moved = resized = False
    marks, samples = {}, bytearray()
    sent, layers = {}, {}  # The bytes of each image that isn't placed yet, and what each layer got.

    def finish(keys, chunks):
        """An upload's last part has come: the image is as large as it says, and is kept."""
        global edits
        pixels = base64.b64decode(b"".join(chunks), validate=True)
        image = int(keys["i"])
        if shared:
            if areas and sent:
                problems.append("multiple pending RGB uploads prevent matching areas to camera slots")
            name = pixels.decode("ascii")
            if keys["t"] != "s" or name not in reader.frames:
                problems.append("expected a validated shared object")
                return
            if shared_png:
                width, height = indexed_images.bind(name, image)
            else:
                width, height = int(keys["s"]), int(keys["v"])
            if options.check_marks:
                marks[image] = reader.marks.pop(name)
        elif keys["f"] == "100":
            if "o" in keys or keys["a"] != "t" or not png:
                problems.append(f"unexpected PNG transfer: {keys}")
            (width, height), palette, indices = decode_png(
                pixels, indexed=indexed, expected_palette=expected_palette)
            if indexed_images:
                indexed_images.upload(image, (width, height), palette, indices)
                if options.check_marks:
                    marks[image] = marker_green(palette, indices)
        else:
            if auto and keys.get("o") != "z":
                problems.append("expected zlib fallback")
            if keys.get("o") == "z":
                pixels = zlib.decompress(pixels)
            if png and keys["a"] == "t":
                if not options.frame_edits or begin < first_end or pixels.count(0) != len(pixels):
                    problems.append(f"expected a PNG transfer or a blank canvas for row edits: {keys}")
                needs_edits.add(int(keys["i"]))
            width, height = int(keys["s"]), int(keys["v"])
            if len(pixels) != width * height * int(keys["f"]) // 8:
                problems.append(f"image {keys} came as {len(pixels)} bytes")
        size = sum(len(chunk) for chunk in chunks)
        if keys["a"] == "f":
            first = int(keys.get("y", 0))
            if not options.frame_edits or image not in sent or any(key[0] == image for key in placements):
                problems.append(f"unexpected edit or edit to a visible image: {keys}")
                return
            if keys.get("r") != "1" or keys.get("X") != "1" or keys.get("x") != "0":
                problems.append(f"expected an overwrite of whole rows: {keys}")
            if (first != rows_edited.get(image, 0) or width != images[image][0]
                    or first + height > images[image][1]):
                problems.append(f"missing, overlapping or out-of-bounds rows: {keys}")
            rows_edited[image] = first + height
            sent[image] += size
            edits += 1
        else:
            images[image] = (width, height)
            sent[image] = size

    for command in GRAPHICS.finditer(output):
        keys = dict(pair.split("=") for pair in command[1].decode().split(","))
        action = keys.get("a")
        if keys.get("i") == "1" and command.start() < first_end:
            continue  # Only the one-pixel edit probe uses this ID.
        if command[2] and len(command[2]) > 4096:
            problems.append("Kitty chunk over 4096 bytes")
        if options.rust and upload is not None and action == "d" and keys.get("d") == "I":
            partial_bases += upload[0]["a"] == "t"
            resizing = options.resize_in_flight and command.start() < first_end
            if upload[0]["i"] != keys["i"] or (not resizing and command.start() < output.rfind(FRAME_END)):
                problems.append("aborted the wrong upload or kept drawing after an abort")
            elif resizing and upload[0]["a"] == "t" and uploads == 1:
                resize_aborted = True
            upload = None
        if action in ("t", "f") or (upload is not None and action is None):
            transmitted += command.end() - command.start()
        if upload is not None:
            expected_action = "f" if upload[0]["a"] == "f" else None
            if action != expected_action or set(keys) - {"a", "m", "q"}:
                problems.append(f"a command came in the middle of an upload: {keys}")
            upload[1].append(command[2] or b"")
        elif action in ("t", "f"):
            if options.rust and action == "t" and int(keys["i"]) in images:
                problems.append("overwrote a live image")
            begin = command.start()
            upload = (keys, [command[2] or b""])
            uploads += action == "t"
        elif action == "p":
            puts += 1
            image = int(keys["i"])
            if image not in images:
                problems.append(f"a placement of image {image}, which isn't there")
                continue
            width, height = images[image]
            if image in needs_edits and image not in rows_edited:
                problems.append("placed a blank canvas instead of a PNG or edited image")
            if image in rows_edited:
                if rows_edited.pop(image) != height:
                    problems.append(f"placed an incomplete edit of image {image}")
                needs_edits.discard(image)
                edited_images += 1
            x, y, w, h = (int(keys[name]) for name in "xywh")
            if x < 0 or y < 0 or w < 1 or h < 1 or x + w > width or y + h > height:
                problems.append(f"a placement shows {keys}, outside its image of {width}x{height}")
            for name, cell in (("X", CELL_WIDTH), ("Y", CELL_HEIGHT)):
                if name in keys and not 0 <= int(keys[name]) < cell:
                    problems.append(f"a placement is offset by more than a cell: {keys}")
            previous = placements.get((image, keys["p"]))
            if "c" in keys:
                c, r = int(keys["c"]), int(keys["r"])
                needs_fresh = field or shared_png
                if needs_fresh and image in sent:
                    scale = float(settings.get("scale", 0.375 if field else 0.5))
                    expected_size = field_raster(c * CELL_WIDTH, r * CELL_HEIGHT, scale)
                    if (width, height) != expected_size:
                        problems.append(f"sample raster {width}x{height} does not match {expected_size} at {c}x{r}")
                # The old image may be stretched for a tick. Wait for a new one.
                if options.resize and (c, r) == (cols, rows) and (not needs_fresh or image in sent):
                    resized = True
                if previous and any(previous[name] != keys[name] for name in "xywh"):
                    moved = True
            placements[(image, keys["p"])] = keys
            if image in sent:
                if indexed_images:
                    indexed_images.place(image)
                if options.check_marks:
                    # Fit the width, preserving cell shape. Crop or pad below
                    # the mark. Resize-only placements reuse the same number.
                    green = marks.pop(image)
                    columns = [(2*i + 1) * width // 768 for i in range(384)]
                    for j in range(240):
                        start = columns[j] * width
                        if start >= len(green):
                            samples.extend(bytes((240-j) * 384))
                            break
                        samples.extend(green[start+i] for i in columns)
                layer = layers.setdefault(int(keys.get("z", 0)), [0, 0])
                layer[0], layer[1] = layer[0] + 1, layer[1] + sent.pop(image)
        elif action == "d" and keys["d"] == "I":
            if indexed_images:
                indexed_images.delete(int(keys["i"]))
            images.pop(int(keys["i"]), None)
            needs_edits.discard(int(keys["i"]))
            rows_edited.pop(int(keys["i"]), None)
            sent.pop(int(keys["i"]), None)
            placements = {key: value for key, value in placements.items() if key[0] != int(keys["i"])}
        elif action == "d" and keys["d"] == "i":
            placements.pop((int(keys["i"]), keys["p"]), None)
        elif action == "d" and keys["d"] == "A":
            if rows_edited or any(2 <= image <= 13 for image in sent):
                problems.append("left an unplaced sheet behind")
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
    if options.frame_edits and not edited_images:
        problems.append("no image was replaced in bands")
    if options.rust:
        if options.resize_in_flight and not resize_aborted:
            problems.append("the resize did not interrupt an upload")
        skies = layers.get(1, [0])[0]
        spirals = (skies if settings.get("scene") != "stars" else 0) if composite else layers.get(2, [0])[0]
        expected_counts.update(uploads=uploads - partial_bases, upload_bytes=transmitted, edits=edits,
                               skies=skies, spirals=spirals, shared_bytes=reader.bytes if shared else 0)
        if trace:
            from flight_profile import (batch_gaps, check_deadlines, check_upload_spacing, interval_stats,
                                        poses, read_trace, scheduled_ticks, summarize)

            with trace:
                trace.seek(0)
                rows = read_trace(trace)
            result = summarize(rows)
            counts = rows[-1]
            if indexed_images:
                try:
                    indexed_images.check_trace(rows)
                    print(f"matched {len(indexed_images.placed)} fresh PNG8 checksums")
                except ValueError as error:
                    problems.append(str(error))
            elif any(r.get("png8_crc32", -1) != -1 for r in rows):
                problems.append("unexpected PNG8 checksum in a different format")
            if options.expect_timer or "limit_reached" in counts:
                if counts.get("limit_reached") != int(options.expect_timer) or any(r["limit_reached"] for r in rows[:-1]):
                    problems.append("trace timer outcome does not match the observed exit")
                if counts.get("resizes") != int(bool(options.resize)):
                    problems.append("trace resize count does not match the test terminal")
            for key, expected_count in expected_counts.items():
                if counts[key] != expected_count:
                    problems.append(f"trace {key}={counts[key]}, measured {expected_count}")
            if any(result[s + "_cpu_pct"] <= 0 for s in ("process", "paint", "encode", "write")):
                problems.append("missing CPU samples")
            if "wake_us" in counts:
                try:
                    check_deadlines(rows, fps)
                    if composite and mbps > 0:
                        check_upload_spacing(rows, mbps)
                except ValueError as error:
                    problems.append(str(error))
                for i, row in enumerate(rows):
                    if place_ms and row["skies"] > (rows[i-1]["skies"] if i else 0):
                        if row["elapsed_us"] < row["scheduled_us"] + 1000 * place_ms:
                            problems.append(f"early placement at tick {row['ticks']}")
                if not place_ms and counts.get("place_wait_us", 0):
                    problems.append("waited for placement without a delay")
                if options.resize_before_place:
                    first = next((r for r in rows if r["uploads"]), None)
                    if not first or first["batches"] or not first.get("place_wait_us"):
                        problems.append("resize missed the wait before the first placement")
                longest = max(batch_gaps(rows, 0), key=lambda gap: gap["gap_ms"], default=None)
                if longest:
                    print("longest sender gap {gap_ms:.3f} ms, {to_wake_ms:.3f} before wake, "
                          "{work_ms:.3f} after, {expired_ticks} expired, {shm_waits} shared waits".format(**longest))
            if composite and not mbps:
                try:
                    slots = scheduled_ticks(poses(rows), fps, float(settings.get("speed", 1)))
                    if options.check_marks:
                        seen = subprocess.check_output([options.check_marks, "--decode"], input=samples,
                                                       timeout=10).decode().splitlines()
                        if seen != list(map(str, slots)):
                            problems.append(f"expected camera slots {slots}, read {seen}")
                        else:
                            print(f"matched {len(slots)} marked placements to their trace")
                except ValueError as error:
                    problems.append(str(error))
            if adaptive == "crowd":
                changes = [b["elapsed_us"] / 1e6 for a, b in zip(rows, rows[1:])
                           if a["crowd_changes"] != b["crowd_changes"]]
                print(f"density changes at {changes} s, maximum fade {result['max_crowd_fade']}/1000")
                if options.expect_crowd_changes is not None and len(changes) != options.expect_crowd_changes:
                    problems.append(f"expected {options.expect_crowd_changes} density changes")
            elif counts.get("crowd_changes") or result.get("max_crowd_fade"):
                problems.append("changed density without adaptive=crowd")
            if adaptive in ("1", "crowd"):
                transitions = [b["elapsed_us"] / 1e6 for a, b in zip(rows, rows[1:])
                               if a["rate_changes"] != b["rate_changes"]]
                print(f"adaptive changes at {transitions} s, skipped {counts['skipped_ticks']} ticks")
                if options.expect_rate_changes is not None and len(transitions) != options.expect_rate_changes:
                    problems.append(f"expected {options.expect_rate_changes} adaptive changes")
                if options.resume_after and len(transitions) == 2:
                    if not (transitions[0] < options.resume_after < transitions[1]
                            and transitions[1] - transitions[0] >= 4 and counts['skipped_ticks'] > 0):
                        problems.append("expected sustained pressure, half-rate frames and a slow recovery")
            elif counts["rate_changes"] or counts["skipped_ticks"]:
                problems.append("changed rate without adaptation")
            if len(frames) > 1:
                # The read containing the end of a synchronized update. A
                # single read can complete several batches, including resizes.
                gaps = [(b - a) * 1000 for a, b in zip(frames, frames[1:])]
                timing = interval_stats(gaps, fps)
                print(f"PTY reader batch intervals at target {fps} Hz, "
                      f"p95 error {timing['fresh_p95_error_ms']:.3f} ms, "
                      f"p99 error {timing['fresh_p99_error_ms']:.3f} ms, "
                      f"longest {max(gaps):.3f} ms, "
                      f"short {timing['fresh_short']}, late {timing['fresh_late']}")
            print(f"checked {len(rows)} trace ticks against the terminal stream")
        expected = {1} if composite or settings.get("scene") == "stars" else {1, 2}
        if images or sent or placements:
            problems.append("the Rust command left images behind")
        if options.check_motion:
            if indexed_images:
                try:
                    indexed_images.check_motion()
                except ValueError as error:
                    problems.append(str(error))
            if shared and len(set(reader.frames.values())) < 2:
                problems.append("identical shared frames")
            if layers.get(max(expected), [0])[0] < 2 or (not composite and not moved):
                problems.append("expected replacement images and motion")
    else:
        expected = {1, 2, 3}
        if float(settings.get("through", 1)) > 0:
            expected.update((4, 5, 6))
        if options.check_motion and (not moved or layers.get(3, [0])[0] < 2):
            problems.append("expected both crop motion and a replacement near sheet")
    if frames and not expected <= layers.keys():
        problems.append("missing a sheet")
    if options.resize and not resized:
        problems.append("no placement at the new size")

if not options.no_graphics and not png_error and not shm_error:
    if options.rust and options.stats:
        report = output[-TAIL_SIZE:].partition(LEFT_ALTERNATE_SCREEN)[2].decode(errors="replace").strip()
        fields = dict(re.findall(r"(\w+)=(\S+)", report))
        selected = requested
        if auto:
            selected = "shm" if shared else "png" if png else "zlib"
        pane = f"{COLUMNS * CELL_WIDTH}x{ROWS * CELL_HEIGHT}"
        if fields.get("palette", "standard") != palette_name:
            problems.append("unexpected palette in stats")
        for key, value in dict(expected_counts, format=selected, pane_px=pane, target_fps=fps,
                               resizes=int(bool(options.resize)), limit_reached=int(options.expect_timer)).items():
            if fields.get(key) != str(value):
                problems.append(f"stats {key}={fields.get(key)}, expected {value}")
        try:
            check_gaps(fields, composite, shared, fps)
            held = float(fields.get("place_wait_ms", 0))
            if not 0 <= held <= float(fields["elapsed_ms"]) or (held and not place_ms):
                problems.append("unexpected placement wait")
            requested_seed = int(settings.get("seed", 0 if field else 3))
            actual_seed = int(fields["seed"])
            if field and requested_seed == 0:
                if not 0 < actual_seed < 2**64:
                    problems.append("expected a replayable nonzero field seed")
            elif requested_seed != actual_seed:
                problems.append(f"stats seed={actual_seed}, expected {requested_seed}")
            if options.frame_edits and int(fields["edits"]) < 1:
                problems.append("no row edits recorded")
            first_tick, ticks = int(fields["first_batch_tick"]), int(fields["ticks"])
            first_ms, elapsed_ms = float(fields["first_batch_ms"]), float(fields["elapsed_ms"])
            if options.expect_timer and elapsed_ms + 0.1 < float(settings["seconds"]) * 1000:
                problems.append("the saver reported an early timer exit")
            if frames and not (1 <= first_tick <= ticks - len(frames) + 1 and 0 <= first_ms <= elapsed_ms):
                problems.append("first batch timing disagrees with the run totals")
            hz = float(fields["sender_hz"])
            gap, long_gaps = float(fields["sender_max_ms"]), int(fields["sender_gt25"])
            # A slow PTY reader can see several updates in a single read. Check
            # relationships at the sender without equating the two clocks.
            intervals = max(0, len(frames) - 1)
            if not (0 <= long_gaps <= intervals and (gap >= 25 if long_gaps else 0 <= gap <= 25)):
                problems.append("long gap count disagrees with the longest sender interval")
            if intervals:
                # Allow for rounding to 0.01 Hz and 0.1 ms.
                if not (hz > 0 and 1000 * intervals / (hz + 0.005) <= elapsed_ms - first_ms + 0.1):
                    problems.append("sender intervals exceed the time after the first batch")
            elif hz or gap:
                problems.append("reported a sender interval without two batches")
            if sys.platform in ("darwin", "linux") and not 0 <= float(fields["saver_cpu_pct"]) < float("inf"):
                problems.append("invalid saver CPU usage")
        except (KeyError, ValueError) as error:
            problems.append(f"missing or invalid Rust statistics: {error}")
    if not frames:
        problems.append(f"it drew nothing: {output[-200:]!r}")
    else:
        seconds = frames[-1] - frames[0]
        rate = (len(frames) - 1) / seconds if seconds else 0
        if options.timing_only:
            print(f"{len(frames)} batches, {rate:.1f} a second (image validation disabled)")
        else:
            print(f"{len(frames)} frames, {rate:.1f} a second, {uploads - partial_bases} images sent, {puts} placements")
        if len(frames) > fps * seconds + 3:
            problems.append(f"exceeded {fps} fps")
        if not options.timing_only and mbps > 0 and closed_at:
            # Each transfer buys a delay before the next. Allow one transfer in flight.
            budget = max(1, mbps) * 1e6 / 8 * (closed_at - frames[0])
            if replacements > budget + largest:
                problems.append(f"replacement uploads exceed {mbps:g} Mbps plus one transfer")
    if frames and options.stats:
        ran, first = (closed_at or ended) - measuring, frames[0] - measuring
        waits = [later - earlier for earlier, later in zip(frames, frames[1:])]
        threshold = 1.5 / fps
        late = sum(wait > threshold for wait in waits)
        processor = usage.ru_utime + usage.ru_stime
        memory = usage.ru_maxrss / (1 << 20 if sys.platform == "darwin" else 1 << 10)
        megabytes = received / 1e6
        print(f"pane {COLUMNS * CELL_WIDTH}x{ROWS * CELL_HEIGHT}, first frame after {first:.3f} s")
        p95 = sorted(waits)[(95 * len(waits) - 1) // 100] if waits else 0
        print(f"p95 gap {p95 * 1000:.1f} ms")
        print(f"longest wait for a frame {max(waits, default=0) * 1000:.0f} ms, "
              f"{late} waits of over {threshold * 1000:.1f} ms")
        print(f"processor {processor:.1f} s, {100 * processor / ran:.0f}% of a core, memory {memory:.0f} MiB at most")
        print(f"sent {megabytes:.0f} MB, {megabytes / ran:.2f} MB a second")
        for start, end in options.window:
            report_window(start, end, frames, frame_bytes, measuring)
        if not options.timing_only:
            print(f"replacement uploads {replacements / 1e6:.2f} MB, largest transfer {largest / 1e6:.3f} MB")
            if edits:
                print(f"{edits} row edits, {edited_images} edited images placed")
            for z, (count, size) in sorted(layers.items()):
                names = {1: "filtered" if composite else "sky", 2: "spiral"} if options.rust else LAYERS
                print(f"  {names.get(z, z)}: {count} images, {size / 1e6:.1f} MB")
        if options.rust:
            print(report)
    if closed_at is None:
        problems.append("it was still running six seconds after the key")
    elif options.expect_timer and key_at is not None:
        problems.append("the timer did not end the flight before the key")
    elif not options.expect_timer and key_at is None:
        problems.append(f"exited before the key with status {status}: {output[-200:]!r}")
    elif status != 0:
        problems.append(f"it left with status {status}")
    elif missing := [mode for mode in RESTORED if mode not in output[-TAIL_SIZE:]]:
        problems.append(f"it didn't put the terminal back: {missing}")
    elif options.expect_timer:
        print("closed on the timer without a key")
    else:
        print(f"closed {closed_at - key_at:.3f} s after dismissal")

for problem in problems[:10]:
    print("FAIL", problem, file=sys.stderr)
if problems:
    sys.exit(1)
if areas:
    try:
        areas.write(options.sample_areas, slots)
    except (OSError, ValueError) as error:
        sys.exit(f"FAIL {error}")
print("PASS terminal" + (": no graphics" if options.no_graphics else ""))
