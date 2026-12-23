#!/usr/bin/env python3
"""Run a program and print its memory footprint whenever it moves.

    python3 tests/footprint_timeline.py PROGRAM [ARG...]

It samples every 20 ms for up to ten seconds and prints a line each time the
footprint has moved by more than 8 MiB. Times count from the launch.
docs/gpu-pipeline.md uses it to time how long Metal keeps its memory after the
last pass. macOS only.
"""

import ctypes
import subprocess
import sys
import time

RUSAGE_INFO_V0 = 0


class Rusage(ctypes.Structure):
    _fields_ = [("uuid", ctypes.c_uint8 * 16)] + [
        (name, ctypes.c_uint64)
        for name in (
            "user_time",
            "system_time",
            "pkg_idle_wkups",
            "interrupt_wkups",
            "pageins",
            "wired_size",
            "resident_size",
            "phys_footprint",
            "proc_start_abstime",
            "proc_exit_abstime",
        )
    ]


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    libproc = ctypes.CDLL("/usr/lib/libproc.dylib")
    usage = Rusage()
    child = subprocess.Popen(sys.argv[1:], stdout=subprocess.DEVNULL)
    start = time.monotonic()
    last = None
    while child.poll() is None and time.monotonic() - start < 10:
        if libproc.proc_pid_rusage(child.pid, RUSAGE_INFO_V0, ctypes.byref(usage)) == 0:
            mib = usage.phys_footprint / 1048576
            if last is None or abs(mib - last) > 8:
                print(f"{(time.monotonic() - start) * 1000:7.0f} ms  {mib:6.1f} MiB")
                last = mib
        time.sleep(0.02)
    child.kill()


if __name__ == "__main__":
    main()
