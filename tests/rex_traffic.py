#!/usr/bin/env python3
"""Measure the Mac Rex server's built-in Tailscale traffic during a Hubble flight.

Run in the pane you are viewing. The 24.3-second flight ends on its own or on a key.
The counters cover the entire network helper. The script writes no log files.
"""
import argparse
from collections import Counter
from contextlib import contextmanager
import csv
from dataclasses import dataclass, field, replace
import json
import os
from pathlib import Path
import queue
import shlex
import subprocess
import sys
import threading
import time

REX = ("rex", "--autostart=false", "--timeout=3s")


def read(*args, env=None):
    return subprocess.check_output(args, text=True, timeout=5, stderr=subprocess.DEVNULL, env=env)


@dataclass(frozen=True)
class Helper:
    server: str
    pid: int
    started: str
    apps: frozenset
    endpoint: str = ""
    log_path: str = field(default="", compare=False)
    listed: tuple = field(default=(), compare=False)


def helper():
    status = json.loads(read(*REX, "server", "status", "--json"))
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
    # The server logs local wall time to whole seconds. Save the bounds
    # of this one call, independent of the monotonic network samples.
    before = int(time.time())
    raw = read(*REX, "client", "ls", "--json")
    listed = before, int(time.time())
    clients = json.loads(raw)
    apps = frozenset(c["client_id"] for c in clients.get("clients") or []
                     if c.get("connection_state") == "connected" and (c.get("info") or {}).get("kind") == "app"
                     and (c.get("principal") or {}).get("transport") == "tailscale")
    return Helper(status["instance_id"], pid, started, apps,
                  status.get("endpoint") or "", status.get("log_path") or "", listed)


def log_tail(log, limit):
    with log.open("rb") as stream:
        length = stream.seek(0, os.SEEK_END)
        offset = max(0, length - limit * 1024)
        stream.seek(offset)
        tail = stream.read(length - offset)
    if offset:
        tail = tail.partition(b"\n")[2]  # skip a possibly partial line
    return tail.decode(errors="replace").splitlines()[-limit:]


def server_log(target, limit):
    # The detached log command can fail inside a Rex pane even when the
    # local server identifies its own log. Never persist records or print
    # identifiers. Only use the known local server for the fallback.
    if not isinstance(target.log_path, str):
        raise ValueError("invalid server log path")
    log = Path(target.log_path)
    try:
        if log.is_absolute() and log.suffix == ".log" and not log.is_symlink() and log.is_file():
            return log_tail(log, limit)
    except OSError:
        pass
    if not target.endpoint.startswith("unix://"):
        raise ValueError("missing local server address")
    return read(*REX, "-S", target.endpoint, "server", "logs", "--lines", str(limit)).splitlines()


def request(line, method):
    if "control request complete " not in line or f" netapi_method={method}" not in line:
        return {}
    # Rex can quote values containing spaces, including node names.
    fields = dict(word.split("=", 1) for word in shlex.split(line) if "=" in word)
    if fields.get("netapi_method") != method:
        return {}
    if not all(fields.get(key) for key in ("listener", "rpc_status", "request_id")):
        raise ValueError("unrecognized Rex control request record")
    return fields


def marker(lines, listed):
    # The first client.list may only appear after the flight starts. Find
    # both markers in the final log. Other local calls can share a second.
    if not listed or not 0 <= listed[1] - listed[0] <= 5:
        raise ValueError("invalid client.list clock window")
    stamps = {time.strftime("%Y/%m/%d %H:%M:%S", time.localtime(t))
              for t in range(listed[0], listed[1] + 1)}
    matches = []
    for index, line in enumerate(lines):
        if line[:19] not in stamps:
            continue
        event = request(line, "client.list")
        if event.get("listener") == "unix" and event["rpc_status"] == "200":
            matches.append(index)
    if len(matches) != 1:
        raise ValueError("missing or ambiguous client.list marker")
    return matches[0]


def stream_counts(lines, start, finish):
    begin, end = marker(lines, start), marker(lines, finish)
    if begin >= end or start[1] >= finish[0]:
        raise ValueError("overlapping or reversed client.list markers")
    # If the tail starts or ends partway through a boundary second, a
    # concurrent client.list could stand in for a lost or delayed record.
    first = time.strptime(lines[0][:19], "%Y/%m/%d %H:%M:%S")
    last = time.strptime(lines[-1][:19], "%Y/%m/%d %H:%M:%S")
    if first[:6] >= time.localtime(start[0])[:6] or last[:6] <= time.localtime(finish[1])[:6]:
        raise ValueError("incomplete boundary seconds in the Rex server log")
    # Read in log order, including requests in either boundary second.
    pairs = Counter()
    for line in lines[begin + 1:end]:
        event = request(line, "data.connect")
        if event.get("listener") != "tailscale" or event["rpc_status"] != "200":
            continue
        if not event.get("node") or not event.get("block_id"):
            raise ValueError("missing node or block in Rex stream request")
        pairs[event["node"], event["block_id"]] += 1
    return sum(pairs.values()), max(pairs.values(), default=0)


def stream_report(initial, final):
    try:
        # Give even an idle server a record beyond the last client.list.
        # This read-only check happens after nettop has stopped.
        if final.listed and final.endpoint.startswith("unix://"):
            delay = final.listed[1] + 1 - time.time()
            if 0 < delay <= 1:
                time.sleep(delay)
            # A login shell can set XDG_STATE_HOME after the app launched
            # the server. Only this pinned lookup needs the Mac default.
            env = os.environ.copy()
            if not final.log_path:
                env.pop("XDG_STATE_HOME", None)
            status = json.loads(read(*REX, "-S", final.endpoint, "server", "status", "--json", env=env))
            if not isinstance(status, dict) or status.get("instance_id") != final.server:
                raise ValueError("server changed before the log read")
            if not final.log_path:
                final = replace(final, log_path=status.get("log_path") or "")
        lines = server_log(final, 4096)
    except (OSError, subprocess.SubprocessError, ValueError):
        reason = "server log unavailable"
    else:
        try:
            total, most = stream_counts(lines, initial.listed, final.listed)
            return f"Tailscale data_connects={total} max_per_node_block={most}", total == 0
        except ValueError:
            reason = "incomplete or ambiguous log window"
    return f"Tailscale data_connects=unknown ({reason})", False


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


@dataclass(frozen=True)
class Traffic:
    # Keep the exact outbound count separate from the rounded display rates.
    bytes_out: int
    past_exit: float
    intervals: list


def measure(take, start, finished, observe=False, after=1):
    # The first sample after exit still belongs to the flight. Keep all
    # subsequent intervals separate, even if output continues for a while.
    previous = start
    peak = 0.
    first, count, rates = start, 0, []
    while True:
        current = take()
        peak = max(peak, step(previous, current))
        count += 1
        if observe and count % 10 == 0:
            rates.append(8 * (current[2] - first[2]) / (current[0] - first[0]) / 1e6)
            first = current
        if current[0] >= finished:
            break
        previous = current
    tail = current
    tail_rates = []
    for _ in range(after):
        sample = take()
        tail_rates.append(step(tail, sample))
        tail = sample
    result = [("flight", interval(start, current) + f" peak_out_mbps={peak:.3f}"),
              ("after ", interval(current, tail))]
    if rates:
        result.append(("out_mbps_per_10_samples", " ".join(f"{rate:.1f}" for rate in rates)))
    if after > 1:
        result.append(("after_out_mbps_per_sample", " ".join(f"{rate:.3f}" for rate in tail_rates)))
    return Traffic(current[2] - start[2], current[0] - finished, result)


def flight_intervals(take, start, finished, observe=False, after=1):
    return measure(take, start, finished, observe, after).intervals


def flight(settings):
    options = dict(scene="pass", mode="filtered", format="auto", scale="0.375", fps="60", seconds="24.3")
    for setting in settings:
        key, sep, value = setting.partition("=")
        if not sep or not key or not value or key.startswith("-"):
            raise ValueError("expected a Hubble setting such as format=png")
        options[key] = value
    binary = Path(__file__).resolve().parents[1] / "rust/target/release/hubble-hd"
    return [str(binary), *(f"{k}={v}" for k, v in options.items()), "--stats"]


def check_report(report, observe=False):
    # At low fps a short timer can expire before the painter's first result.
    # A successful exit alone does not prove we sent any images.
    fields = dict(word.split(b"=", 1) for word in report.split() if b"=" in word)
    if int(fields.get(b"batches", b"0")) <= 0:
        raise ValueError("no completed Hubble updates in the exit report")
    if fields.get(b"limit_reached") != b"1":
        raise ValueError("flight ended early. Keep the same pane until the timer ends")
    count = int(fields.get(b"resizes", b"-1"))
    if count < 0 or (count and not observe):
        raise ValueError("expected a flight with a stable pane size")
    return count


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="check the counters without launching Hubble")
    parser.add_argument("--observe", action="store_true",
                        help="include local Rex stream-request counts and traffic over time, even with resizes")
    parser.add_argument("--after", type=int, default=1, metavar="N",
                        help="measure N more one-second intervals after the flight (1–120, default 1)")
    parser.add_argument("settings", nargs="*", metavar="key=value", help="override the Filtered fly-through settings")
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("this diagnostic uses macOS nettop")
    if not 1 <= args.after <= 120:
        parser.error("--after must be between 1 and 120 samples")
    if args.check and (args.settings or args.after != 1):
        parser.error("--check does not run the flight or measure its tail")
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
        if args.after > 1:
            print(f"After Hubble exits, leave the pane idle for about {args.after} seconds until the report.",
                  flush=True)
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
                resizes = check_report(result.stderr, args.observe)
                intervals.extend(flight_intervals(take, start, finished, args.observe, args.after))
            finally:
                sys.stderr.buffer.write(result.stderr)
                sys.stderr.buffer.flush()
    final = helper()
    if final != target:
        raise ValueError("server, helper or connected Tailscale apps changed during the check")
    if args.observe:
        message, quiet = stream_report(target, final)
        print(message)
        if not quiet or (not args.check and resizes):
            print("Observation only. Could not confirm a stable stream and pane size.")
    for label, values in intervals:
        print(label, values)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, IndexError, csv.Error) as error:
        sys.exit(f"Cannot measure Rex Tailscale traffic. {error}")
