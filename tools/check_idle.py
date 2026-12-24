"""Observe a fresh batch of managed Hubble idle flights. Never change Rex or its viewers."""
import argparse
from datetime import datetime
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import time

import release

WINDOWS = sys.platform == "win32"


def processes():
    """Return PID, executable and cumulative CPU seconds for Hubble only."""
    if WINDOWS:
        command = r"""
        Get-Process -Name hubble-hd -ErrorAction SilentlyContinue | ForEach-Object {
            '{0} {1} {2}' -f $_.Id, $_.CPU.ToString([cultureinfo]::InvariantCulture), $_.Path
        }
        exit 0
        """
        output = subprocess.check_output(["pwsh", "-NoProfile", "-NonInteractive", "-Command", command],
                                         text=True, timeout=10)
    else:
        output = subprocess.check_output(["ps", "-axo", "pid=,time=,comm="], text=True, timeout=10)
    for line in output.splitlines():
        if line.strip():
            pid, clock, path = line.split(None, 2)
            if Path(path).name.lower() in ("hubble-hd", "hubble-hd.exe"):
                cpu = sum(float(x) * 60**i for i, x in enumerate(reversed(clock.split(":"))))
                yield int(pid), Path(path), cpu


class Cycle:
    """One watcher launch, with the same viewer sequence in each session."""
    def __init__(self, pair, sessions):
        self.pair, self.sessions = pair, sessions
        self.start = False
        self.counts = {}
        self.requests = set()
        self.releases = set()
        self.single = self.zero = None

    @property
    def count(self):
        if len(self.counts) == self.sessions and len(set(self.counts.values())) == 1:
            return next(iter(self.counts.values()))
        return None

    def event(self, line):
        if "idle: started " in line:
            if self.start or not line.endswith(f"idle: started hubble-hd in {self.sessions} session(s)"):
                raise SystemExit("Unexpected idle batch or session count")
            self.start = True
        if not self.start:
            return
        if any(msg in line for msg in ("closing savers", "replaced by", "watching:", "cannot renew")):
            raise SystemExit("Watcher or flight changed during the check")
        stamp = datetime.fromisoformat(line[:19])
        view = re.search(r"viewers (\S+) apps=(\S+)", line)
        if view:
            session, total = view.groups()
            if total == "unknown" or (session not in self.counts and len(self.counts) == self.sessions):
                raise SystemExit("Ambiguous viewer state")
            new = int(total)
            if session not in self.counts and new != (2 if self.pair else 1):
                raise SystemExit("Unexpected starting viewer count")
            self.counts[session] = new
            if not self.zero and new > 1:
                # Rex may replace a viewer process during the one-viewer sample.
                # The next 2 -> 1 transition needs its own full grace interval.
                self.single = None
            if new == 0:
                if self.pair and (self.single is None or (stamp - self.single).total_seconds() < 10):
                    raise SystemExit("Keep one viewer attached for at least ten seconds")
                if self.zero:
                    raise SystemExit("Repeated disconnect")
                if self.count == 0:
                    self.zero = stamp
            elif self.zero and len(self.requests) != self.sessions:
                raise SystemExit("Viewer returned before the pause")
            elif self.count == 1 and self.single is None:
                self.single = stamp
        if "requesting pause for " in line:
            block = line.split()[-1]
            if (self.count != 0 or block in self.requests or len(self.requests) == self.sessions
                    or (stamp - self.zero).total_seconds() < 10):
                raise SystemExit("Unexpected or early pause")
            self.requests.add(block)
        if "releasing pause for " in line:
            block = line.split()[-1]
            if not any(self.counts.values()) or block not in self.requests or block in self.releases:
                raise SystemExit("Unexpected resume")
            self.releases.add(block)


def rates(first, now, cpu):
    start, counters = first
    return {pid: 100 * (cpu[pid] - value) / (now - start) for pid, value in counters.items()}


def report(label, values):
    print(label, ", ".join(f"PID {pid} {value:.2f}%" for pid, value in values.items()), flush=True)


def monitor(log, exe, pair, timeout, sessions=1):
    if list(processes()) or list(log.parent.glob("pause-*")):
        raise SystemExit("Dismiss existing flights and check for stale pause files first")
    end = time.monotonic() + timeout
    cycle = Cycle(pair, sessions)
    pids = before = held = resumed = sampled_since = None
    announced = False
    active = paused = {}
    with log.open(encoding="utf-8") as stream:
        stream.seek(0, 2)
        print("Waiting for idle. Leave the host idle.", flush=True)
        while time.monotonic() < end:
            time.sleep(0.5)
            for line in stream:
                cycle.event(line.rstrip())
            if not cycle.start:
                continue
            rows = list(processes())
            if any(path != exe for _, path, _ in rows):
                raise SystemExit("Wrong executable")
            cpu = {pid: value for pid, _, value in rows}
            if pids is None and len(cpu) < sessions:
                continue
            if len(cpu) != sessions or (pids is not None and pids != set(cpu)):
                raise SystemExit("Unexpected flight count or PID changed")
            pids = set(cpu)
            now = time.monotonic()
            leases = list(log.parent.glob("pause-*"))
            # Process enumeration can take a second on Windows. Read events
            # that arrived during it before interpreting the lease count.
            for line in stream:
                cycle.event(line.rstrip())
            if not cycle.requests:
                if pair and cycle.count == 2 and not announced:
                    print("Two viewers. Disconnect one and leave the other connected.", flush=True)
                    announced = True
                if leases:
                    raise SystemExit("Unexpected pause file")
                if not cycle.zero and sampled_since != cycle.single:
                    sampled_since = cycle.single
                    active, before = {}, None
                if cycle.count == 1 and before is None:
                    before = now, cpu
                if before and not active and now - before[0] >= (11 if pair else 3):
                    active = rates(before, now, cpu)
                    report("Active CPU", active)
                    if cycle.count != 1 or min(active.values()) <= 1:
                        raise SystemExit("No single-viewer rendering evidence")
                    print("Active. Disconnect the last viewer and wait for the resume prompt.", flush=True)
            elif not cycle.releases:
                if len(cycle.requests) < sessions:
                    continue
                if not active or len(leases) != sessions:
                    raise SystemExit("Missing active sample or pause file")
                if held is None:
                    held = now, cpu
                if not paused and now - held[0] >= 5:
                    paused = rates(held, now, cpu)
                    report("Paused CPU", paused)
                    if any(not 0 <= paused[i] < min(5, active[i] / 2) for i in pids):
                        raise SystemExit("Unexpected paused CPU")
                    print("Reconnect now.", flush=True)
            else:
                if cycle.requests != cycle.releases or not all(cycle.counts.values()):
                    continue
                if not paused or leases:
                    raise SystemExit("Missing paused sample or leftover pause file")
                if resumed is None:
                    resumed = now, cpu
                if now - resumed[0] >= 3:
                    after = rates(resumed, now, cpu)
                    report("Resumed CPU", after)
                    if any(after[i] <= max(1, 2 * paused[i]) for i in pids):
                        raise SystemExit("Insufficient CPU activity after return")
                    print("PASS same pinned processes, pause and resume. Check visible motion separately.")
                    return
    raise SystemExit("Timed out waiting for the idle cycle. Restore any disconnected viewers.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=release.TARGETS)
    parser.add_argument("--log", type=Path)
    parser.add_argument("--two-viewers", action="store_true")
    parser.add_argument("--sessions", type=int, default=1, help="expected attached sessions")
    parser.add_argument("--timeout", type=int, default=240)
    args = parser.parse_args()
    if args.sessions < 1:
        parser.error("Expected at least one session")
    if sys.platform != ("win32" if "windows" in args.target else "darwin"):
        parser.error("Use the matching Mac or Windows host")
    if WINDOWS:
        data = Path(os.environ["LOCALAPPDATA"]) / "rex"
        state = data / "state"
    else:
        data = Path.home() / ".local/share/rex"
        state = Path(os.getenv("XDG_STATE_HOME") or Path.home() / ".local/state") / "rex"
    tag, _, _, digest = (release.package.ROOT / "native" / (args.target + ".txt")).read_text().split()
    exe = data / "hubble/managed" / digest / ("hubble-hd.exe" if WINDOWS else "hubble-hd")
    if hashlib.sha256(exe.read_bytes()).hexdigest() != digest:
        raise SystemExit("Installed binary differs from checkout pin")
    print(f"Verified {tag} {args.target}", flush=True)
    monitor(args.log or state / "screensaver/watcher.log", exe, args.two_viewers, args.timeout, args.sessions)


if __name__ == "__main__":
    main()
