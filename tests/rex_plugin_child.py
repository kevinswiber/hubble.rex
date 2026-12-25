#!/usr/bin/env python3
"""Stand in for Hubble under `hubble-hd rex-plugin --program`. See rex_plugin.py.

It reports what it was given, one JSON object per line, then what happens to it. `x` ends it with
status 0, `q` with status 3. HUBBLE_TEST can hold `stubborn`, to ignore SIGTERM, and `flood`, to
write more than any buffer holds before it reports.
"""
import fcntl
import json
import os
import select
import signal
import struct
import sys
import termios
import tty

FLOOD = 3_000_000


def report(**what):
    os.write(1, json.dumps(what).encode() + b"\n")


def size():
    rows, columns, width, height = struct.unpack("HHHH", fcntl.ioctl(0, termios.TIOCGWINSZ, bytes(8)))
    return [columns, rows, width, height]


def inherited():
    """Open descriptors beyond the terminal's own three."""
    found = []
    for fd in range(3, 256):
        try:
            os.fstat(fd)
        except OSError:
            continue
        found.append(fd)
    return found


def main():
    mode = os.environ.get("HUBBLE_TEST", "").split(",")
    before = inherited()
    tty.setraw(0)
    wake, tell = os.pipe()
    os.set_blocking(tell, False)
    signal.set_wakeup_fd(tell)
    for number in (signal.SIGTERM, signal.SIGWINCH):
        signal.signal(number, lambda *_: None)
    if "flood" in mode:
        left = memoryview(b"." * FLOOD)
        while left:
            left = left[os.write(1, left):]
    report(event="start", pid=os.getpid(), args=sys.argv[1:], size=size(), inherited=before,
           env={name: os.environ.get(name) for name in
                ("TERM", "COLORTERM", "REX_PLUGIN_PIPES", "SCREENSAVER_PAUSE_FILE")},
           leader=os.getsid(0) == os.getpid(), foreground=os.tcgetpgrp(0) == os.getpid())
    while True:
        ready = select.select([0, wake], [], [])[0]
        if wake in ready:
            for number in os.read(wake, 64):
                if number == signal.SIGWINCH:
                    report(event="size", size=size())
                elif "stubborn" not in mode:
                    report(event="stopped")
                    return 0
        if 0 in ready:
            keys = os.read(0, 4096)
            if keys == b"x":
                report(event="bye")
                return 0
            if keys == b"q":
                os.write(1, b"no luck\r\n")
                return 3
            report(event="input", keys=keys.decode("latin1"))


if __name__ == "__main__":
    sys.exit(main())
