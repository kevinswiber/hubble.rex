#!/usr/bin/env python3
"""Measure one Hubble flight in a Rex pane: the saver, the Rex server and the Mac app together.

Run it from a shell outside the pane. Keep the pane in front in the Mac app with nothing over it.

    python3 tests/rex_pipeline.py --block BLOCK --out DIR --label gpu1 -- scene=field seed=3 format=shm gpu=1

It warms up, waits, then flies. Process CPU time and CPU energy come from proc_pid_rusage about
every 100 ms. GPU time for each process comes from ioreg. GPU energy for the whole chip comes from
a build of tests/gpu_energy.swift passed with --gpu-energy. System power comes from the battery's
telemetry, which closes a mean once a minute. So the flight starts a few seconds before one of
those minutes and outlasts it. Nothing here needs administrator rights.

It writes LABEL.samples.csv and LABEL.idle.csv with the samples, LABEL.readings.json with the
readings and the set-up, and LABEL.flight.txt and LABEL.warm.txt with what each saver printed.
tests/rex_pipeline_summary.py turns those into tables.
"""

import argparse
import ctypes
import hashlib
import json
import math
import os
from pathlib import Path
import plistlib
import queue
import resource
import shutil
import subprocess
import sys
import threading
import time

BUNDLED = Path.home() / (
    "Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/"
    "Rex Server.app/Contents/MacOS/rex"
)
LIBC = ctypes.CDLL(None, use_errno=True)
LIBC.mach_absolute_time.restype = ctypes.c_uint64
LIBC.mach_host_self.restype = ctypes.c_uint


class Timebase(ctypes.Structure):
    _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]


TIMEBASE = Timebase()
LIBC.mach_timebase_info(ctypes.byref(TIMEBASE))
HOST = LIBC.mach_host_self()
COLUMNS = (
    "t_us,saver_cpu_ns,saver_pcore_ns,saver_energy_nj,saver_rss,saver_footprint,"
    "server_cpu_ns,server_energy_nj,app_cpu_ns,app_energy_nj,helper_cpu_ns,"
    "saver_instructions,saver_cycles,server_pcore_ns,server_instructions,server_cycles,"
    "app_pcore_ns,app_instructions,app_cycles"
)


def nanos(ticks):
    return ticks * TIMEBASE.numer // TIMEBASE.denom


def now_ns():
    return nanos(LIBC.mach_absolute_time())


def usage(pid):
    """What one of our own processes has used so far, or None once it's gone."""
    words = (ctypes.c_uint64 * 128)()  # rusage_info_v6, as 8-byte words after a 16-byte UUID
    if pid is None or LIBC.proc_pid_rusage(pid, 6, ctypes.byref(words)):
        return None
    return {
        "cpu": nanos(words[2] + words[3]),
        "pcore": nanos(words[38] + words[39]),
        "energy": words[42],
        "instructions": words[31],
        "cycles": words[32],
        "rss": words[8],
        "footprint": words[9],
        "start": nanos(words[10]),
    }


def host_ticks():
    """User, system, idle and nice ticks summed over every core."""
    ticks = (ctypes.c_uint * 4)()
    count = ctypes.c_uint(4)
    LIBC.host_statistics(HOST, 3, ctypes.byref(ticks), ctypes.byref(count))
    return list(ticks)


def run(*command):
    return subprocess.run(command, capture_output=True, check=False).stdout


def battery():
    record = plistlib.loads(run("ioreg", "-r", "-c", "AppleSmartBattery", "-a"))[0]
    kept = ("AccumulatedSystemLoad", "SystemLoadAccumulatorCount", "SystemLoad",
            "AccumulatedSystemEnergyConsumed", "AccumulatedWallEnergyEstimate")
    reading = {key: record["PowerTelemetryData"][key] for key in kept}
    reading["UpdateTime"] = record["UpdateTime"]
    reading["ExternalConnected"] = record.get("ExternalConnected")
    return reading


def gpu_time():
    """Nanoseconds of GPU time each process has had, by pid, while it lives."""
    totals = {}
    for client in plistlib.loads(run("ioreg", "-r", "-c", "AGXDeviceUserClient", "-a")):
        creator = client.get("IOUserClientCreator", "")
        if not creator.startswith("pid "):
            continue
        pid = int(creator[4:].split(",")[0])
        spent = sum(entry.get("accumulatedGPUTime", 0) for entry in client.get("AppUsage", []))
        totals[pid] = totals.get(pid, 0) + spent
    return totals


def ps_cpu(pid):
    """CPU seconds of a process we can't read ourselves, to ps's hundredth of a second."""
    text = run("ps", "-o", "cputime=", "-p", str(pid)).decode().strip()
    if not text:
        return None
    days, _, clock = text.rpartition("-")
    seconds = 0.0
    for part in clock.split(":"):
        seconds = seconds * 60 + float(part)
    return seconds + 86400 * int(days or 0)


class GpuEnergy:
    def __init__(self, path):
        self.child = path and subprocess.Popen([path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def read(self):
        if not self.child:
            return None
        self.child.stdin.write("\n")
        self.child.stdin.flush()
        ticks, energy = self.child.stdout.readline().split()
        return {"ns": nanos(int(ticks)), "nj": int(energy)}


class Flight:
    def __init__(self, args):
        self.args = args
        self.rex_path = args.rex or shutil.which("rex") or str(BUNDLED)
        self.out = Path(args.out)
        self.out.mkdir(parents=True, exist_ok=True)
        who = json.loads(self.rex("whoami", "--json"))
        apps = [client for client in json.loads(self.rex("client", "ls", "--json"))["clients"]
                if client.get("info", {}).get("kind") == "app"]
        macs = [client for client in apps if client["info"].get("platform") == "macos"]
        if len(macs) != 1:
            sys.exit(f"expected one Mac app, found {len(macs)}")
        helper = run("pgrep", "-P", str(who["pid"]), "-f", "rex-net-tailscale").split()
        self.pids = {
            "server": who["pid"],
            "app": macs[0]["principal"]["pid"],
            "helper": int(helper[0]) if helper else None,
            "compositor": int(run("pgrep", "-x", "WindowServer").split()[0]),
        }
        binary = Path(args.binary).resolve()
        self.binary = binary
        self.meta = {
            "label": args.label, "settings": args.settings, "block": args.block, "pids": self.pids,
            "server_version": who.get("rex_version"), "app_version": macs[0]["info"].get("version"),
            "apps": [f'{client["info"].get("label")} {client["info"].get("version")}' for client in apps],
            "binary_bytes": binary.stat().st_size,
            "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
            "cores": os.cpu_count(),
        }
        self.energy = GpuEnergy(args.gpu_energy)
        self.readings = []
        self.jobs = queue.Queue()
        threading.Thread(target=self.work, daemon=True).start()

    def rex(self, *words):
        return subprocess.run([self.rex_path, "--autostart=false", "--timeout=3s", *words],
                              capture_output=True, text=True, check=True).stdout

    def work(self):
        while True:
            job = self.jobs.get()
            job()
            self.jobs.task_done()

    def front(self):
        asn = run("lsappinfo", "front").decode().strip()
        return run("lsappinfo", "info", "-only", "name", asn).decode().split('"')[1]

    def reading(self, tag, saver=None, launched=None):
        """Everything that costs a subprocess. Kept to a few moments so it barely loads the flight."""
        start = now_ns()
        gpu = gpu_time()
        entry = {
            "tag": tag,
            "ns": start,
            "t_us": None if launched is None else (start - launched) // 1000,
            "gpu_ns": {name: gpu.get(pid) for name, pid in
                       (("saver", saver), ("app", self.pids["app"]), ("compositor", self.pids["compositor"]))},
            "gpu_energy": self.energy.read(),
            "compositor_cpu_s": ps_cpu(self.pids["compositor"]),
            "host_ticks": host_ticks(),
            "battery": battery(),
            "wall": time.time(),
        }
        entry["took_us"] = (now_ns() - start) // 1000
        self.readings.append(entry)

    def launch(self, name, settings):
        pid_file = self.out / f"{self.args.label}.{name}.pid"
        pid_file.unlink(missing_ok=True)
        stats = self.out / f"{self.args.label}.{name}.txt"
        self.rex("send-key", "-b", self.args.block, "ctrl+u")
        self.rex("send", "--submit", "-b", self.args.block,
                 f"sh -c 'echo $$ > {pid_file}; exec {self.binary} {settings} --stats 2> {stats}'")
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            text = pid_file.read_text().strip() if pid_file.exists() else ""
            if text:
                return int(text)
            time.sleep(0.001)
        sys.exit("the saver didn't start in the pane")

    def dismiss(self):
        self.rex("send-key", "-b", self.args.block, "q")

    def watch(self, seconds, saver=None, key_at=None, marks=()):
        """Sample every 100 ms for the given time, or until the saver exits."""
        rows = []
        first = usage(saver) if saver else None
        launched = first["start"] if first else now_ns()
        marks = list(marks)
        key_sent = False
        due = time.monotonic()
        while True:
            at = now_ns()
            mine = usage(saver) if saver else None
            if saver and mine is None:
                break
            server, app, helper = (usage(self.pids[name]) for name in ("server", "app", "helper"))
            age = (at - launched) / 1e9
            rows.append((
                (at - launched) // 1000,
                *((mine[key] for key in ("cpu", "pcore", "energy", "rss", "footprint")) if mine else (0,) * 5),
                server["cpu"], server["energy"], app["cpu"], app["energy"], helper["cpu"] if helper else 0,
                *((mine["instructions"], mine["cycles"]) if mine else (0, 0)),
                server["pcore"], server["instructions"], server["cycles"],
                app["pcore"], app["instructions"], app["cycles"],
            ))
            if marks and age >= marks[0][0]:
                tag = marks.pop(0)[1]
                self.jobs.put(lambda tag=tag: self.reading(tag, saver, launched))
            if key_at is not None and not key_sent and age >= key_at:
                key_sent = True
                self.jobs.put(self.dismiss)
            if not saver and age >= seconds:
                break
            if saver and age > seconds + 20:
                sys.exit("the saver didn't leave after the key")
            due += 0.1
            time.sleep(max(0.0, due - time.monotonic()))
        self.jobs.join()
        return launched, rows

    def write(self, name, rows):
        path = self.out / f"{self.args.label}.{name}.csv"
        path.write_text(COLUMNS + "\n" + "".join(",".join(map(str, row)) + "\n" for row in rows))

    def fly(self):
        args = self.args
        self.meta["front_before"] = self.front()
        saver = self.launch("warm", args.settings)
        self.watch(args.warm, saver, key_at=args.warm)
        time.sleep(2)

        # The battery closes a mean once a minute. Start a little before one of those minutes.
        launch_at = time.time() + args.idle + 1
        if args.minute:
            closed = battery()["UpdateTime"]
            launch_at = closed + 60 * math.ceil((launch_at + args.lead - closed) / 60) - args.lead
            self.meta["minute_from"] = launch_at + args.lead
        time.sleep(max(0.0, launch_at - args.idle - 0.5 - time.time()))
        self.reading("idle_start")
        _, rows = self.watch(args.idle)
        self.reading("idle_end")
        self.write("idle", rows)
        time.sleep(max(0.0, launch_at - time.time()))

        mine = resource.getrusage(resource.RUSAGE_SELF), resource.getrusage(resource.RUSAGE_CHILDREN)
        saver = self.launch("flight", args.settings)
        marks = [(0.3, "start")] + [(age, f"at_{age:g}") for age in args.read_at if age < args.seconds - 1]
        marks.append((args.seconds - 1, "end"))
        launched, rows = self.watch(args.seconds, saver, key_at=args.seconds, marks=marks)
        after = resource.getrusage(resource.RUSAGE_SELF), resource.getrusage(resource.RUSAGE_CHILDREN)
        self.meta["observer_cpu_s"] = sum(b.ru_utime + b.ru_stime - a.ru_utime - a.ru_stime
                                          for a, b in zip(mine, after))
        self.meta["first_sample_us"] = rows[0][0]
        self.meta["saver_pid"] = saver
        self.reading("after")
        if args.minute:
            deadline = time.time() + 20
            while battery()["UpdateTime"] < self.meta["minute_from"] + 60 and time.time() < deadline:
                time.sleep(1)
            self.reading("minute_closed")
        self.meta["front_after"] = self.front()
        self.write("samples", rows)
        (self.out / f"{args.label}.readings.json").write_text(
            json.dumps({"meta": self.meta, "launched_ns": launched, "readings": self.readings}, indent=1) + "\n")

        until = min(45.0, args.seconds) * 1e6
        kept = [row for row in rows if row[0] <= until]
        span = (kept[-1][0] - kept[0][0]) / 1e6
        share = {name: (kept[-1][column] - kept[0][column]) / 1e7 / span
                 for name, column in (("saver", 1), ("server", 6), ("app", 8))}
        stats = (self.out / f"{args.label}.flight.txt").read_text()
        words = dict(word.split("=", 1) for word in stats.split() if "=" in word)
        print(f'{args.label}: saver {share["saver"]:.2f}% server {share["server"]:.2f}% app {share["app"]:.2f}% '
              f'total {sum(share.values()):.2f}% over {span:.1f} s, first sample {rows[0][0] / 1000:.0f} ms, '
              f'fresh_hz {words.get("fresh_hz")} pane {words.get("pane_px")} resizes {words.get("resizes")} '
              f'gpu_frames {words.get("gpu_frames")} gpu_failed {words.get("gpu_failed")} '
              f'front {self.meta["front_before"]!r} then {self.meta["front_after"]!r}')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--block", required=True, help="the pane's block ID")
    parser.add_argument("--out", required=True, help="directory for the flight's files")
    parser.add_argument("--label", required=True, help="name for this flight's files")
    parser.add_argument("--binary", default="rust/target/release/hubble-hd")
    parser.add_argument("--rex", help="the rex command, if it isn't on PATH")
    parser.add_argument("--gpu-energy", help="a build of tests/gpu_energy.swift")
    parser.add_argument("--seconds", type=float, default=70, help="flight time before the key")
    parser.add_argument("--warm", type=float, default=3, help="warm-up time before its key")
    parser.add_argument("--idle", type=float, default=5, help="idle sample before the flight")
    parser.add_argument("--lead", type=float, default=5, help="launch this long before the power minute")
    parser.add_argument("--no-minute", dest="minute", action="store_false",
                        help="don't line the flight up with the battery's minute")
    parser.add_argument("--read-at", type=float, nargs="*", default=[15, 30, 45],
                        help="flight ages for the GPU and power readings")
    parser.add_argument("settings", nargs="+", help="saver settings, after --")
    args = parser.parse_args()
    args.settings = " ".join(args.settings)
    Flight(args).fly()


if __name__ == "__main__":
    main()
