#!/usr/bin/env python3
"""Standalone Rex playback probe. Record 00–44 looping at two requested delays."""

import argparse
import base64
import os
import secrets
import select
import signal
import struct
import termios
import time
import tty
import zlib


def picture(n):
    """Indexed PNG with a decimal counter and a machine-readable pose_watch strip."""
    digits = ("75557", "26227", "71747", "71717", "55711",
              "74717", "74757", "71111", "75757", "75717")
    word = n << 8 | ((n * 37 & 255) ^ 0xa5)
    bits = [(word >> shift) & 1 for shift in reversed(range(24))]
    rows = [bytes(52)] * 2
    bar = bytes(2) + bytes([1]*26) + bytes(24)
    rows += [bar, bytes(3) + bytes(bits) + bytes(25),
             bytes(3) + bytes(1-b for b in bits) + bytes(25), bar]
    rows += [bytes(52)] * 5
    for a, b in zip(digits[n // 10], digits[n % 10]):
        cells = f"{int(a):03b}0{int(b):03b}"
        rows += [bytes(12) + bytes(int(c) for c in cells for _ in range(4)) + bytes(12)] * 4
    rows += [bytes(52)] * 5

    def chunk(key, data):
        return struct.pack(">I", len(data)) + key + data + struct.pack(">I", zlib.crc32(key + data))

    # Single-pixel cells blur together under bilinear enlargement in a pane.
    # Replicate before encoding so the reader can sample solid cell centers.
    scale = 4
    raw = b"".join((b"\0" + b"".join(bytes([v]) * scale for v in row)) * scale
                   for row in rows)
    png = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBB3x", 52 * scale, len(rows) * scale, 8, 3))
           + chunk(b"PLTE", bytes(3) + b"\xff"*3) + chunk(b"IDAT", zlib.compress(raw))
           + chunk(b"IEND", b""))
    return base64.b64encode(png)


def send(data):
    while data:
        size = os.write(1, data)
        if not size:
            raise OSError("terminal closed")
        data = data[size:]


def packet(keys):
    return b"\033_G" + keys + b"\033\\"


def wait(seconds, reply=b""):
    end = time.monotonic() + seconds
    while select.select([0], [], [], max(0, end - time.monotonic()))[0]:
        data = os.read(0, 512)
        if not data or not reply.startswith(data):
            raise SystemExit("Stopped on input or unexpected terminal reply")
        reply = reply[len(data):]
        if not reply:
            return
    if reply:
        raise SystemExit("Missing frame acknowledgement")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--redraw", action="store_true",
                      help="compare automatic playback with and without 10 Hz text updates")
    mode.add_argument("--select", action="store_true",
                      help="select frames at 10 Hz, then request automatic 33/33/34 ms playback")
    mode.add_argument("--mixed", action="store_true",
                      help="compare constant 33 ms with repeating 33/33/34 ms")
    mode.add_argument("--constant33", action="store_true",
                      help="repeat the same constant 33 ms delay twice")
    mode.add_argument("--threshold", action="store_true",
                      help="compare constant 32 and 34 ms delays instead of the 30 and 40 fps targets")
    parser.add_argument("--reverse", action="store_true",
                        help="run the text updates first with --redraw")
    args = parser.parse_args()
    if args.reverse and not args.redraw:
        parser.error("--reverse requires --redraw")
    passes = ((32,) * 3, (34,) * 3) if args.threshold else ((33, 33, 34), (25, 25, 25))
    if args.redraw:
        passes = ((33, 33, 34),) * 2
    if args.constant33:
        passes = ((33,) * 3,) * 2
    if args.mixed or args.select:
        passes = ((33,) * 3, (33, 33, 34))
    if not os.isatty(0) or not os.isatty(1) or not os.path.samestat(os.fstat(0), os.fstat(1)):
        raise SystemExit("Run inside a Rex terminal pane")
    frames = [picture(n) for n in range(45)]
    cols, rows = os.get_terminal_size()
    if cols < 24 or rows < 4:
        raise SystemExit("Use a larger pane")
    image = secrets.randbelow(800000) + 100000
    original = termios.tcgetattr(0)
    for sig in (signal.SIGHUP, signal.SIGTERM):
        signal.signal(sig, system_exit)

    def cmd(keys):
        send(packet(f"{keys},i={image},q=2".encode()))

    try:
        tty.setraw(0)
        send(b"\033[?1049h\033[?25l\033[?1000h\033[?1006h")
        for index, gaps in enumerate(passes):
            manual = args.select and index == 0
            label = "Explicit selection at 10 Hz" if manual else f"Requested {sum(gaps)/3:.2f} ms"
            redraw = args.redraw and index == (0 if args.reverse else 1)
            if args.redraw:
                label = "Text updates" if redraw else "Quiet"
            send(f"\033[H\033[2K{label}. Press any key to stop.".encode())
            for n, data in enumerate(frames):
                action = f"a=f,z={gaps[n % 3]}" if n else "a=t"
                send(packet(f"{action},t=d,f=100,i={image},q=0,m=0;".encode() + data))
                frame = f",r={n+1}" if n else ""
                wait(1.5, packet(f"i={image}{frame};OK".encode()))
            cmd(f"a=a,r=1,z={gaps[0]}")
            cmd("a=a,s=1")
            cmd("a=a,c=1")
            send(b"\033[2;1H")
            cmd(f"a=p,p=1,c={cols},r={rows-1},C=1,z=1")
            wait(1)
            if manual:
                start = time.monotonic()
                for i in range(80):
                    cmd(f"a=a,c={i % 45 + 1}")
                    wait(max(0, start + (i + 1) / 10 - time.monotonic()))
            else:
                cmd("a=a,s=3,v=16")
                if redraw:
                    # Change only the reserved text row. Do not touch the image.
                    start = time.monotonic()
                    for tick in range(80):
                        send(f"\033[1;1HText updates {tick:02d}".encode())
                        wait(max(0, start + (tick + 1) / 10 - time.monotonic()))
                else:
                    wait(8)
            cmd("a=a,s=1")
            if args.redraw and index == 1:
                # A positive control for the reader, outside automatic playback.
                send(b"\033[H\033[2KCheck 44 then 22")
                for frame in (45, 23):
                    cmd(f"a=a,c={frame}")
                    wait(0.5)
            cmd("a=d,d=I")
    finally:
        try:
            cmd("a=d,d=I")
            send(b"\033[?1006l\033[?1000l\033[?25h\033[?1049l")
        finally:
            termios.tcsetattr(0, termios.TCSANOW, original)


def system_exit(*_):
    raise SystemExit(1)


if __name__ == "__main__":
    main()
