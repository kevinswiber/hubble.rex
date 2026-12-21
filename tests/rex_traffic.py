#!/usr/bin/env python3
"""Measure the Mac Rex server's built-in Tailscale traffic during a Hubble flight.

Run in the pane you are viewing. The 24.3-second flight ends on its own or on a key.
The counters cover the entire network helper. The script writes no log files.
"""
import argparse
from contextlib import contextmanager
import csv
from dataclasses import dataclass
import json
import os
from pathlib import Path
import queue
import subprocess
import sys
import threading
import time


def read(*args):
    return subprocess.check_output(args, text=True, timeout=5, stderr=subprocess.DEVNULL)


@dataclass(frozen=True)
class Helper:
    server: str
    pid: int
    started: str
    apps: frozenset


def helper():
    rex = ("rex", "--autostart=false", "--timeout=3s")
    status = json.loads(read(*rex, "server", "status", "--json"))
    if status["you"]["transport"] != "unix" or (status.get("tailscale") or {}).get("state") != "running":
        raise ValueError("use the local Mac server with built-in Tailscale running")
    parent = str(int(status["pid"]))
    try:
        pid = int(read("/usr/bin/pgrep", "-P", parent, "-x", "rex-net-tailscale"))
    except (subprocess.CalledProcessError, ValueError) as error:
        raise ValueError("expected one rex-net-tailscale child of the local server") from error
    started = read("/bin/ps", "-p", str(pid), "-o", "ppid=,lstart=").strip()
    if not started or started.split()[0] != parent:
        raise ValueError("could not confirm the Tailscale helper's parent")
    clients = json.loads(read(*rex, "client", "ls", "--json"))
    apps = frozenset(c["client_id"] for c in clients.get("clients") or []
                     if c.get("connection_state") == "connected" and (c.get("info") or {}).get("kind") == "app"
                     and (c.get("principal") or {}).get("transport") == "tailscale")
    return Helper(status["instance_id"], pid, started, apps)


def counters(text, pid):
    """nettop can include a time column. The process column has a blank heading."""
    rows = csv.reader(text.splitlines())
    header = next(rows, [])
    name = header.index("")
    matches = [r for r in rows if len(r) > name and r[name].endswith(f".{pid}")]
    if len(matches) != 1:
        raise ValueError("expected one network total for the Rex Tailscale helper")
    values = tuple(int(matches[0][header.index(k)]) for k in ("bytes_in", "bytes_out"))
    if min(values) < 0:
        raise ValueError("invalid network counter")
    return values


@contextmanager
def samples(pid):
    # Starting a fresh nettop for each sample loses bytes on closed sockets.
    # Follow one process summary continuously. macOS STDBUF1=L flushes each
    # row to the pipe so a timestamp never waits on a full output buffer.
    command = ["/usr/bin/nettop", "-n", "-P", "-x", "-p", str(pid), "-J", "bytes_in,bytes_out", "-s", "1", "-L", "0"]
    rows = queue.SimpleQueue()

    def collect(stream):
        header = ""
        try:
            for line in stream:
                if "bytes_in" in line:
                    header = line
                elif line.strip():
                    rows.put((time.monotonic(), *counters(header + line, pid)))
        except (OSError, ValueError, IndexError, csv.Error) as error:
            rows.put(error)
        finally:
            rows.put(None)

    def take():
        try:
            row = rows.get(timeout=3)
        except queue.Empty as error:
            raise ValueError("no live network sample within three seconds") from error
        if row is None:
            raise ValueError("network counter stream ended")
        if isinstance(row, Exception):
            raise row
        return row

    # Leave this pipe open. With stdin at EOF nettop spun at more than one
    # full core on the test Mac. Only Hubble should read the real terminal.
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
                          env={**os.environ, "STDBUF1": "L"}) as monitor:
        reader = threading.Thread(target=collect, args=(monitor.stdout,))
        reader.start()
        try:
            yield take
        finally:
            monitor.terminate()
            try:
                monitor.wait(timeout=2)
            except subprocess.TimeoutExpired:
                monitor.kill()
                monitor.wait()
            reader.join()


def interval(first, last):
    seconds, received, sent = (b - a for a, b in zip(first, last))
    if seconds <= 0 or min(received, sent) < 0:
        raise ValueError("network counters decreased or time did not advance")
    return f"seconds={seconds:.3f} bytes_in={received} bytes_out={sent} out_mbps={8 * sent / seconds / 1e6:.3f}"


def step(first, last):
    seconds, received, sent = (b - a for a, b in zip(first, last))
    if not 0.5 <= seconds <= 1.5 or min(received, sent) < 0:
        raise ValueError("missed a one-second sample or network counters decreased")
    return 8 * sent / seconds / 1e6


def flight_intervals(take, start, finished):
    # The first sample after exit brackets the whole flight. A final sample
    # shows any traffic still flowing after the terminal has been restored.
    previous = start
    peak = 0.
    while True:
        current = take()
        peak = max(peak, step(previous, current))
        if current[0] >= finished:
            break
        previous = current
    tail = take()
    step(current, tail)
    return [("flight", interval(start, current) + f" peak_out_mbps={peak:.3f}"),
            ("after ", interval(current, tail))]


def flight(settings):
    options = dict(scene="pass", mode="filtered", format="auto", scale="0.375", fps="60", seconds="24.3")
    for setting in settings:
        key, sep, value = setting.partition("=")
        if not sep or not key or not value or key.startswith("-"):
            raise ValueError("expected a Hubble setting such as format=png")
        options[key] = value
    binary = Path(__file__).resolve().parents[1] / "rust/target/release/hubble-hd"
    return [str(binary), *(f"{k}={v}" for k, v in options.items()), "--stats"]


def check_report(report):
    # At low fps a short timer can expire before the painter's first result.
    # A successful exit alone does not prove we sent any images.
    fields = dict(word.split(b"=", 1) for word in report.split() if b"=" in word)
    if int(fields.get(b"batches", b"0")) <= 0:
        raise ValueError("no completed Hubble updates in the exit report")
    if fields.get(b"limit_reached") != b"1" or fields.get(b"resizes") != b"0":
        raise ValueError("flight ended early or changed size. Keep the same pane until the timer ends")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="check the counters without launching Hubble")
    parser.add_argument("settings", nargs="*", metavar="key=value", help="override the Filtered fly-through settings")
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("this diagnostic uses macOS nettop")
    if args.check and args.settings:
        parser.error("--check does not run the flight or take settings")
    if not args.check and not (sys.stdin.isatty() and sys.stdout.isatty()):
        parser.error("run inside a terminal or use --check")
    cmd = flight(args.settings)
    target = helper()
    print(f"Whole Rex Tailscale helper on this Mac. Direct Tailscale apps connected = {len(target.apps)}", flush=True)
    if not target.apps:
        print("No direct Tailscale viewer reported. Traffic could be unrelated to this pane.", flush=True)
    elif len(target.apps) > 1:
        print("Multiple apps share these counters. Cannot isolate the flight.", flush=True)
    if not args.check:
        print("Hubble", *cmd[1:], flush=True)
    with samples(target.pid) as take:
        idle, start = take(), take()
        step(idle, start)
        intervals = [("before", interval(idle, start))]
        if not args.check:
            # Leave terminal I/O attached. Hold the exit report out of the
            # measured stream until the last network sample.
            result = subprocess.run(cmd, stderr=subprocess.PIPE)
            finished = time.monotonic()
            try:
                if result.returncode:
                    return result.returncode
                check_report(result.stderr)
                intervals.extend(flight_intervals(take, start, finished))
            finally:
                sys.stderr.buffer.write(result.stderr)
                sys.stderr.buffer.flush()
    if helper() != target:
        raise ValueError("server, helper or connected Tailscale apps changed during the check")
    for label, values in intervals:
        print(label, values)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, IndexError, csv.Error) as error:
        sys.exit(f"Cannot measure Rex Tailscale traffic. {error}")
