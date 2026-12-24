#!/usr/bin/env python3
"""Run a program and print its memory footprint whenever it moves.

    python3 tests/footprint_timeline.py [--seconds N] [--every S] PROGRAM [ARG...]

It samples every 20 ms for up to N seconds, ten by default, and prints a line
each time the footprint has moved by more than 8 MiB or the system's memory
pressure level has changed. With --every it also prints a line every S seconds.
Each line gives the time since the launch, the footprint, the pressure level
(1 is normal, 2 is warn and 4 is critical) and the swap in use. The last line
is the highest footprint the kernel recorded for the program up to the last
sample. It can be higher than any line above it, because a peak can come and go
between two samples.
The GPU pipeline report uses it to time how long Metal keeps its memory, and to
watch that memory while the Mac is short of it. macOS only.
"""

import argparse
import ctypes
import subprocess
import sys
import time

RUSAGE_INFO_V4 = 4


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
            "child_user_time",
            "child_system_time",
            "child_pkg_idle_wkups",
            "child_interrupt_wkups",
            "child_pageins",
            "child_elapsed_abstime",
            "diskio_bytesread",
            "diskio_byteswritten",
            "cpu_time_qos_default",
            "cpu_time_qos_maintenance",
            "cpu_time_qos_background",
            "cpu_time_qos_utility",
            "cpu_time_qos_legacy",
            "cpu_time_qos_user_initiated",
            "cpu_time_qos_user_interactive",
            "billed_system_time",
            "serviced_system_time",
            "logical_writes",
            "lifetime_max_phys_footprint",
            "instructions",
            "cycles",
            "billed_energy",
            "serviced_energy",
            "interval_max_phys_footprint",
            "runnable_time",
        )
    ]


class SwapUsage(ctypes.Structure):
    _fields_ = [
        ("total", ctypes.c_uint64),
        ("avail", ctypes.c_uint64),
        ("used", ctypes.c_uint64),
        ("pagesize", ctypes.c_uint32),
        ("encrypted", ctypes.c_int),
    ]


libc = ctypes.CDLL(None)
libproc = ctypes.CDLL("/usr/lib/libproc.dylib")


def sysctl(name, value):
    size = ctypes.c_size_t(ctypes.sizeof(value))
    if libc.sysctlbyname(name, ctypes.byref(value), ctypes.byref(size), None, 0) != 0:
        return None
    return value


def pressure_level():
    value = sysctl(b"kern.memorystatus_vm_pressure_level", ctypes.c_int())
    return None if value is None else value.value


def swap_mib():
    value = sysctl(b"vm.swapusage", SwapUsage())
    return None if value is None else value.used / 1048576


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--seconds", type=float, default=10, help="how long to sample")
    parser.add_argument("--every", type=float, help="also print a line this often, in seconds")
    parser.add_argument("program", nargs=argparse.REMAINDER, help="the program and its arguments")
    args = parser.parse_args()
    if not args.program:
        parser.error("name a program to run")

    usage = Rusage()
    # The program's own output goes to stderr, so the timeline can be saved alone.
    child = subprocess.Popen(args.program, stdout=sys.stderr)
    start = time.monotonic()
    last_mib = last_level = peak = None
    due = 0.0
    while child.poll() is None:
        elapsed = time.monotonic() - start
        if elapsed >= args.seconds:
            break
        if libproc.proc_pid_rusage(child.pid, RUSAGE_INFO_V4, ctypes.byref(usage)) == 0:
            mib = usage.phys_footprint / 1048576
            peak = usage.lifetime_max_phys_footprint / 1048576
            level = pressure_level()
            moved = last_mib is None or abs(mib - last_mib) > 8 or level != last_level
            if moved or (args.every and elapsed >= due):
                swap = swap_mib()
                print(
                    f"{elapsed * 1000:7.0f} ms  {mib:6.1f} MiB  level {level}"
                    + ("" if swap is None else f"  swap {swap:.0f} MiB"),
                    flush=True,
                )
                if moved:
                    last_mib, last_level = mib, level
                if args.every:
                    due = (elapsed // args.every + 1) * args.every
        time.sleep(0.02)
    if peak is not None:
        print(f"   peak    {peak:6.1f} MiB", flush=True)
    child.kill()
    child.wait()


if __name__ == "__main__":
    main()
