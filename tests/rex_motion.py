#!/usr/bin/env python3
"""Compare ways of playing the first three seconds of a Hubble tablet clip.

Run in a Rex pane on the Mac. Use an unmetered connection. Each pass uses a three-second clip.
Use --clock for six loops per pass. Use --buffered for two passes with sender stalls. A key or resize stops the comparison.
"""

import argparse
import base64
from contextlib import nullcontext
from dataclasses import dataclass
import fcntl
import gzip
import math
import os
from pathlib import Path
import secrets
import select
import signal
import struct
import subprocess
import sys
import termios
import time
import tty
import zlib

from flight_profile import interval_stats
from png8_reader import field_palette
import rex_traffic as meter


WIDTH, HEIGHT = 333, 450
N = 90
CLOCK_LOOPS = 6
GAPS = (33, 34, 33)  # milliseconds, 100 ms for each three poses
BUFFER_GAPS = (33, 33, 34)
ROLLING_GAPS = (BUFFER_GAPS, (25,) * 3)
GAPS_24 = (42, 41, 42)
# Same images at every delay. Bracket 33⅓ ms to distinguish a timing
# threshold from a fixed extra interval. Each triple repeats 15 times.
SWEEP = ((17, 16, 17), (25,)*3, (32,)*3, BUFFER_GAPS, (34,)*3, GAPS_24, (50,)*3)
AHEAD = 45  # 1.5 seconds of poses
TRAIL = 15  # leave half a second for possible viewer lag
STALL_TICKS = (30, 60, 90, 120)
MODES = ("Live PNG", "Frame numbers", "Rex clock")


def chunk(name, body):
    return struct.pack(">I", len(body)) + name + body + struct.pack(">I", zlib.crc32(name + body))


def mark_pose(pixels, pose):
    """Burn 00–89 into the image so the counter follows the viewer clock."""
    digits = ("75557", "26227", "71747", "71717", "55711",
              "74717", "74757", "71111", "75757", "75717")
    out = bytearray(pixels)
    for y in range(14):
        for x in range(18):
            row, col = (y - 2) // 2, (x - 2) // 2
            value = 0  # field palette 0 is black and 1 is white
            if 0 <= row < 5 and 0 <= col < 7 and col != 3:
                digit = pose // 10 if col < 3 else pose % 10
                value = (int(digits[digit][row]) >> (2 - col % 4)) & 1
            out[y * WIDTH + x] = value
    return bytes(out)


def pictures(path, marked=False, fps=30):
    """Sample the 60 Hz source at the nearest pose, before timing."""
    if fps not in (24, 30):
        raise ValueError("expected 24 or 30 Hz")
    poses = {(i * 60 + fps // 2) // fps: i for i in range(3 * fps)}
    size = WIDTH * HEIGHT
    header = struct.pack(">IIBB3x", WIDTH, HEIGHT, 8, 3)
    with gzip.open(path, "rb") as stream:
        palette = stream.read(768)
        if palette != field_palette():
            raise ValueError("expected a Hubble tablet clip with the field palette")
        prefix = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"PLTE", palette)
        previous = 0
        for n in range(360):
            delta = stream.read(size)
            if len(delta) != size:
                raise ValueError("incomplete tablet clip")
            if n >= N * 2:
                continue
            previous ^= int.from_bytes(delta, "little")
            if n in poses:
                pixels = previous.to_bytes(size, "little")
                if marked:
                    pixels = mark_pose(pixels, poses[n])
                rows = b"".join(b"\0" + pixels[i:i+WIDTH] for i in range(0, size, WIDTH))
                yield prefix + chunk(b"IDAT", zlib.compress(rows, 1)) + chunk(b"IEND", b"")
        if stream.read(1):
            raise ValueError("excess tablet clip data")


def command(keys, body=b""):
    return b"\033_G" + keys.encode("ascii") + body + b"\033\\"


def upload(image, png, frame=0, quiet=2, gaps=GAPS, slot=None):
    first = f"a=f,z={gaps[frame % 3]}," if frame else "a=t,"
    if slot is not None:
        if not frame or slot < 1:
            raise ValueError("replacement needs a one-based frame slot")
        first += f"r={slot},"
    first += f"t=d,f=100,i={image},"
    more = "a=f," if frame else ""
    return b"".join(command((first if i == 0 else more) + f"q={quiet},m={int(i + 3072 < len(png))};",
                            base64.b64encode(png[i:i+3072]))
                    for i in range(0, len(png), 3072))


def delete(image):
    return command(f"a=d,d=I,i={image},q=2")


def place(image, columns, rows, old=None):
    # Leave one text row for the name of the pass. Delete only our last image.
    put = command(f"a=p,i={image},p=1,c={columns},r={rows-1},C=1,z=1,q=2")
    return b"\033[?2026h\033[2;1H" + put + (delete(old) if old else b"") + b"\033[?2026l"


def control(image, keys):
    return command(f"a=a,i={image},{keys},q=2")


def send(data):
    view = memoryview(data)
    while view:
        n = os.write(1, view)
        if n <= 0:
            raise OSError("terminal write failed")
        view = view[n:]


class Stopped(Exception):
    pass


def pane():
    return struct.unpack("HHHH", fcntl.ioctl(0, termios.TIOCGWINSZ, bytes(8)))


def wait(until, size):
    # On the test Mac, select() could add 10 ms to a 33 ms wait even
    # without any image traffic. Keep poll interruptible during long holds.
    events = select.poll()
    events.register(0, select.POLLIN)
    while True:
        if pane() != size:
            raise Stopped("pane changed")
        left = math.ceil(1000 * (until - time.monotonic()))
        if events.poll(max(0, min(50, left))):
            os.read(0, 1024)
            raise Stopped("input received")
        if left <= 0:
            return


def preload(image, frames, size, gaps=GAPS):
    """Require the expected one-based frame ID from Rex for every append."""
    total = 0
    for i, png in enumerate(frames):
        wait(0, size)
        data = upload(image, png, i, quiet=0, gaps=gaps)
        expected = command(f"i={image}" + (f",r={i+1}" if i else "") + ";OK")
        send(data)
        total += len(data)
        deadline = time.monotonic() + 1.5
        reply = b""
        while expected.startswith(reply) and reply != expected:
            if not select.select([0], [], [], max(0, deadline - time.monotonic()))[0]:
                raise ValueError(f"no Rex acknowledgement for frame {i+1}")
            part = os.read(0, 512)
            if not part:
                raise Stopped("terminal closed")
            reply += part
        if reply != expected:
            raise Stopped(f"input or unexpected reply at frame {i+1}")
    gap = control(image, f"r=1,z={gaps[0]}")
    send(gap)
    return total + len(gap)


@dataclass
class Window:
    name: str
    start: float
    end: float
    count: int
    nbytes: int
    times: list
    refills: tuple = ()

    def describe(self):
        text = f"{self.name}  {self.end-self.start:.2f}s  {self.nbytes} PTY bytes"
        if self.times:
            gaps = [1000*(b-a) for a, b in zip(self.times, self.times[1:])]
            stats = interval_stats(gaps, 30)
            if self.refills:
                misses = sum(end > self.start + (i + 1) / 30 for i, _, end in self.refills)
                text += f"  {len(self.refills)} uploads ({misses} past next tick)  selection timing"
            return (text + f"  {self.count} writes  p95 error {stats['fresh_p95_error_ms']:.2f} ms"
                    f"  longest {max(gaps):.2f} ms  late {stats['fresh_late']}")
        return text + (f"  {self.count} acknowledged frames, includes 2s pause" if self.name == "Load"
                       else "  one start command, playback unmeasured")


def run_pass(name, script, size, stalls=(), paced=False, duration=6):
    start = time.monotonic()
    times = []
    earliest = start
    for index, data in enumerate(script):
        deadline = start + index / 30
        if index in stalls:
            deadline += 0.2
        wait(max(deadline, earliest), size)
        if paced:
            # Limit write starts to 40/s while recovering. Preserve the
            # viewer clock, frame gaps, retirement order and original timeline.
            earliest = time.monotonic() + 0.025
        send(data)
        times.append(time.monotonic())
    wait((times[0] if len(times) == 1 else start) + duration, size)
    return Window(name, start, time.monotonic(), len(script), sum(map(len, script)),
                  times if len(script) > 1 else [])


def passes(image, frames, cols, rows, loops=2):
    if len(frames) != N:
        raise ValueError("expected 90 pictures")
    # Only the first placement has no prior image. Keep the loop boundary
    # synchronized, like every other swap, and reuse the encoded commands.
    live = []
    for i, png in enumerate(frames):
        current = image + 1 + i % 2
        live.append(upload(current, png) + place(current, cols, rows, image + 2 - i % 2))
    first = upload(image + 1, frames[0]) + place(image + 1, cols, rows)
    selects = [control(image, f"c={i+1}") for i in range(N)] * loops
    return [first] + live[1:] + live * (loops - 1), selects, [control(image, f"s=3,v={loops + 1}")]


def ring_pass(image, frames, loops, separate=False):
    """Select first, then refill the slot we just left, 44 ticks ahead."""
    for tick in range(loops * N):
        data = control(image, f"c={tick % AHEAD + 1}")
        refill = b""
        future = tick + AHEAD - 1
        if tick and future < loops * N:
            refill = upload(image, frames[future % N], future, quiet=1,
                            slot=future % AHEAD + 1)
        yield (data, refill) if separate else data + refill


def run_phase(name, script, size, offset):
    """Anchor both writes to the same tick so slow uploads cannot shift the clock."""
    selections, refills = [], []
    start = time.monotonic()
    for i, (select_frame, refill) in enumerate(script):
        deadline = start + i / 30
        wait(deadline, size)
        send(select_frame)
        selections.append(time.monotonic())
        if refill:
            if offset:
                wait(deadline + offset, size)
            begin = time.monotonic()
            send(refill)
            refills.append((i, begin, time.monotonic()))
    wait(start + len(script) / 30, size)
    return Window(name, start, time.monotonic(), len(script),
                  sum(len(a) + len(b) for a, b in script), selections, tuple(refills))


def buffered_pass(image, frames, loops=2, retire_old=True, gaps=BUFFER_GAPS):
    """One tick per sender write. Play the acknowledged prefix while appending."""
    # The sender has no playback cursor. Retire on the 30 Hz sender timeline
    # with a lag allowance. Each deletion renumbers the next oldest as 1.
    retire = command(f"a=d,d=f,i={image},r=1,q=1")
    ticks = loops * N if retire_old else loops * N - AHEAD
    for tick in range(ticks):
        data = control(image, "s=2") if tick == 0 else b""
        if retire_old and tick > TRAIL:
            data += retire
        index = AHEAD + tick
        if index < loops * N:
            data += upload(image, frames[index % N], index, quiet=1, gaps=gaps)
        yield data


def compare(frames, reverse=False, buffered=False, refill=False, clock=False,
            deletion=False, frames24=None, sweep=False, rolling_pair=False, selection=False, ring=False, phase=False,
            phase_offset=1 / 60):
    buffered = buffered or refill or clock or rolling_pair
    loops = CLOCK_LOOPS if clock or rolling_pair else 2
    if selection or ring or phase:
        loops = 4
    stalls = tuple(i + cycle for cycle in range(0, loops * N, 2 * N) for i in STALL_TICKS)
    size = pane()
    rows, cols = size[:2]
    if rows < 3 or cols < 24:
        raise ValueError("use a wider or taller pane")
    image = 100000 + secrets.randbelow(800000)
    if len(frames) != N:
        raise ValueError("expected 90 pictures")
    modes = (0, 1, 2)
    names = MODES
    prefix = frames
    gaps = GAPS
    duration = loops * 3
    if sweep:
        prefix = frames[:45]
        modes = tuple(range(1, len(SWEEP) + 1))
        names = ("",) + tuple(f"{sum(g)/3:.2f} ms" for g in SWEEP)
        # Ask for more loops than fit even at the shortest delay.
        scripts = (None,) + tuple([control(image, "s=3,v=16")] for _ in modes)
    elif deletion:
        # Repeat in opposite order. Stop after one clip so even Keep fits
        # in the same memory as the already tested 90-frame preload.
        modes = (1, 2, 2, 1)
        names = ("", "Keep", "Delete")
        prefix = frames[:AHEAD]
        gaps = BUFFER_GAPS
        duration = 4.5  # allow a 24 Hz viewer to finish the requested 30 Hz clip
        scripts = (None, list(buffered_pass(image, frames, 1, retire_old=False)),
                   list(buffered_pass(image, frames, 1)))
    elif frames24 is not None:
        if len(frames24) != 72:
            raise ValueError("expected 72 pictures at 24 Hz")
        modes = (1, 2)
        names = ("", "Preloaded 30 Hz", "Preloaded 24 Hz")
        duration = CLOCK_LOOPS * 3
        start_loop = [control(image, f"s=3,v={CLOCK_LOOPS + 1}")]
        scripts = (None, start_loop, start_loop)
    elif phase:
        modes = (1, 2)
        names = ("", "Immediate refill", f"{phase_offset * 1000:.2f} ms refill")
        prefix = frames[:AHEAD]
        split = list(ring_pass(image, frames, loops, separate=True))
    elif ring:
        modes = (0, 1)
        names = ("Live PNG", "Rolling selection")
        prefix = frames[:AHEAD]
        scripts = (passes(image, frames, cols, rows, loops)[0], list(ring_pass(image, frames, loops)))
    elif selection:
        modes = (0, 1)
        scripts = passes(image, frames, cols, rows, loops)
    else:
        scripts = passes(image, frames, cols, rows)
    if buffered:
        if (AHEAD + TRAIL + 1) * WIDTH * HEIGHT * 4 > 40 * 1024**2:
            raise ValueError("buffer exceeds 40 MiB of decoded RGBA")
        modes = (0, 1)
        names = ("Live PNG", "Buffered PNG")
        prefix = frames[:AHEAD]
        gaps = BUFFER_GAPS
        rolling = list(buffered_pass(image, frames, loops))
        scripts = (scripts[0], rolling)
        if refill:
            modes = (1, 2)
            names = ("", "Burst refill", "Paced refill")
            scripts = (None, rolling, rolling)
        if clock:
            # Kitty v counts the initial state too. Loading mode waits at
            # the tail, so the static control needs normal looping mode.
            modes = (1, 2)
            names = ("", "Preloaded", "Paced refill")
            scripts = (None, [control(image, f"s=3,v={loops + 1}")], rolling)
        if rolling_pair:
            modes = (1, 2)
            names = ("", "Rolling 33.33 ms", "Rolling 25 ms")
            scripts = (None, rolling, list(buffered_pass(image, frames, loops, gaps=ROLLING_GAPS[1])))
    windows = []
    original = termios.tcgetattr(0)
    loaded = False
    try:
        tty.setraw(0, termios.TCSANOW)
        send(b"\033[?1049h\033[?25l\033[?1000h\033[?1006h")
        order = modes[::-1] if reverse else modes
        if deletion and reverse:
            order = (2, 1, 1, 2)
        for n, mode in enumerate(order, 1):
            if rolling_pair:
                gaps = ROLLING_GAPS[mode - 1]
            if sweep:
                gaps = SWEEP[mode - 1]
            if frames24 is not None:
                prefix, gaps = (frames, BUFFER_GAPS) if mode == 1 else (frames24, GAPS_24)
            if clock:
                prefix = frames if mode == 1 else frames[:AHEAD]
            if mode and not loaded:
                send(f"\033[H\033[2KLoading {len(prefix)} frames...".encode())
                start = time.monotonic()
                length = preload(image, prefix, size, gaps)
                loaded = True
                wait(time.monotonic() + 2, size)
                windows.append(Window("Load", start, time.monotonic(), len(prefix), length, []))
            title = f"{n}. {names[mode]}"
            send(b"\033[H\033[2K" + title.encode())
            if mode:
                send(control(image, "s=1") + control(image, "c=1") + place(image, cols, rows))
            wait(time.monotonic() + 1, size)
            if phase:
                windows.append(run_phase(names[mode], split, size, 0 if mode == 1 else phase_offset))
            else:
                windows.append(run_pass(names[mode], scripts[mode], size, stalls if buffered else (),
                                        paced=rolling_pair or deletion or ((refill or clock) and mode == 2), duration=duration))
            wait(time.monotonic() + 0.5, size)
            if mode:
                send(control(image, "s=1"))
                if phase or sweep or buffered or deletion or frames24 is not None or (n == 2 and reverse):
                    send(delete(image))
                    loaded = False
            else:
                send(delete(image + 2))
        return size, windows
    finally:
        try:
            send(b"\033[?2026l" + b"".join(delete(image+i) for i in range(3))
                 + b"\033[?1006l\033[?1000l\033[?25h\033[?1049l")
        finally:
            termios.tcsetattr(0, termios.TCSANOW, original)


def traffic(samples, windows):
    for a, b in zip(samples, samples[1:]):
        meter.step(a, b)
    yield "Whole Mac Rex Tailscale helper, all activity. Playback uses complete interior samples."
    yield "  Total including setup, pauses and load  " + meter.interval(samples[0], samples[-1])
    for window in windows:
        # Include the preload and its two-second settling period. The
        # boundaries can also include adjacent activity. Don't add to total.
        if window.name == "Load":
            left = max(r for r in samples if r[0] <= window.start)
            right = min(r for r in samples if r[0] >= window.end)
            yield "  Around load + 2s pause (includes edges)  " + meter.interval(left, right)
        else:
            inside = [r for r in samples if window.start <= r[0] <= window.end]
            yield "  " + window.name + "  " + (meter.interval(inside[0], inside[-1])
                                               if len(inside) >= 2 else "no complete samples")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("clip", type=Path, help="middle.bin or opening.bin from tablet_motion.py")
    pair = parser.add_mutually_exclusive_group()
    pair.add_argument("--phase8", action="store_true",
                      help="compare separate uploads at 0 and 8 ms after the selection deadline")
    pair.add_argument("--phase", action="store_true",
                      help="compare separate uploads at 0 and 16.67 ms after the selection deadline")
    pair.add_argument("--ring", action="store_true",
                      help="compare live PNG with explicit selection while refilling 45 slots")
    pair.add_argument("--selection", action="store_true",
                      help="compare live PNG with explicit selection of identical preloaded frames")
    pair.add_argument("--sweep", action="store_true",
                      help="play the same 45 preloaded frames at seven different frame delays")
    pair.add_argument("--deletion", action="store_true",
                      help="isolate frame deletion in four single-clip loading-mode trials")
    pair.add_argument("--cadence", action="store_true",
                      help="compare fully preloaded 30 Hz and 24 Hz camera samples")
    pair.add_argument("--rolling", action="store_true",
                      help="compare 33/33/34 and 25 ms viewer delays during identical paced refill schedules")
    pair.add_argument("--clock", action="store_true",
                      help="compare preloaded loops with paced refill for 18 seconds each, with pose numbers")
    pair.add_argument("--refill", action="store_true",
                      help="compare burst and paced refill of the same rolling buffer during sender stalls")
    pair.add_argument("--buffered", action="store_true",
                        help="compare live PNG against a rolling 1.5s buffer with the same sender stalls")
    parser.add_argument("--reverse", action="store_true", help="play the passes in reverse order")
    parser.add_argument("--observe", action="store_true", help="also sample the Mac Rex Tailscale helper")
    args = parser.parse_args()
    phase = args.phase or args.phase8
    if not sys.stdin.isatty() or not sys.stdout.isatty() or not os.path.samestat(os.fstat(0), os.fstat(1)):
        parser.error("run in the Rex terminal pane you are watching")
    if args.observe and sys.platform != "darwin":
        parser.error("--observe requires the Mac hosting Rex")
    intro = ("Two six-second passes with 200 ms sender stalls at 1, 2, 3 and 4s."
             if args.buffered or args.refill else "Three six-second passes.")
    if args.selection or args.ring or phase:
        intro = "Two 12-second passes. Watch 00–89 repeat four times at 30 Hz."
    elif args.sweep:
        intro = "Seven six-second passes. Same 00–44 loop, varying only the requested delay."
    elif args.deletion:
        intro = "Four trials. Each plays 00–89 once, then holds. No injected stalls."
    elif args.cadence:
        intro = "Two 18-second preloaded passes. 30 Hz uses 00–89, 24 Hz uses 00–71."
    elif args.rolling:
        intro = "Two 18-second rolling passes. Watch 00–89 repeat. Both inject twelve 200 ms sender stalls."
    elif args.clock:
        intro = "Two 18-second passes. Watch the 00–89 counter repeat six times per pass."
    else:
        intro += " Expect one restart halfway through each."
    print(intro, "Press a key or click to stop.", flush=True)
    frames = list(pictures(args.clip, marked=phase or args.ring or args.selection or args.rolling or args.sweep or args.clock or args.deletion or args.cadence))
    frames24 = list(pictures(args.clip, marked=True, fps=24)) if args.cadence else None
    target = meter.helper() if args.observe else None
    if target and not target.apps:
        raise ValueError("no built-in Tailscale apps connected, omit --observe for a visual test")
    with (meter.samples(target.pid) if target else nullcontext()) as take:
        samples = [take()] if take else []
        size, windows = compare(frames, args.reverse, args.buffered, args.refill, args.clock,
                                deletion=args.deletion, frames24=frames24, sweep=args.sweep, rolling_pair=args.rolling,
                                selection=args.selection, ring=args.ring, phase=phase,
                                phase_offset=0.008 if args.phase8 else 1 / 60)
        try:
            if take:
                while samples[-1][0] < windows[-1].end + 1:
                    samples.append(take())
        finally:
            loops = 4 if args.selection or args.ring or phase else CLOCK_LOOPS if args.clock else 2
            description = f"Each pass requests {loops} x 3s loops at 30 Hz."
            if args.rolling:
                description = "30 Hz sender, 45 preloaded poses and 495 appends per pass."
            elif args.sweep:
                description = "Requested mean delays. Each pass uses one start command."
            elif args.deletion:
                description = "45 preloaded + 45 appended. Delete adds 74 retirement commands."
            elif args.cadence:
                description = "Six requested loops per pass. No writes during playback after start."
            print(f"Pane {size[2]}x{size[3]}. Sender only. {description}")
            if args.buffered or args.refill or args.clock or args.rolling:
                print("Buffered writes include frame deletions. Playback and viewer lag are unmeasured.")
            for window in windows:
                print(window.describe())
                if args.deletion and window.times:
                    # Delete has extra deletion-only ticks. Compare just the
                    # matching upload intervals, including the final append.
                    times = window.times[:N - AHEAD]
                    gaps = [1000 * (b - a) for a, b in zip(times, times[1:])]
                    print(f"  Last append at {times[-1]-window.start:.3f}s, "
                          f"longest append interval {max(gaps):.2f} ms")
    if target:
        final = meter.helper()
        if target != final:
            raise ValueError("Rex helper or connected apps changed, discard traffic comparison")
        print(f"Built-in Tailscale app connections at both checks = {len(target.apps)}")
        print("\n".join(traffic(samples, windows)))
        print(meter.stream_report(target, final)[0])


if __name__ == "__main__":
    def stop(signum, frame):
        raise Stopped("interrupted")

    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGHUP, stop)
    try:
        main()
    except Stopped as error:
        print(f"Stopped, {error}.")
    except (OSError, ValueError, EOFError, subprocess.SubprocessError, termios.error, zlib.error) as error:
        sys.exit(f"Cannot compare Rex playback. {error}")
