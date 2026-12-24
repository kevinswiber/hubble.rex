"""Observe one new managed Hubble idle flight. Never change Rex or its viewers."""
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
    """Require a single fresh session so the PID and lease are unambiguous."""
    def __init__(self, pair):
        self.pair = pair
        self.start = self.session = self.count = self.zero = self.block = None
        self.released = False
        self.single = None

    def event(self, line):
        if "idle: started " in line:
            if self.start or not line.endswith("idle: started hubble-hd in 1 session(s)"):
                raise SystemExit("Expected one new Hubble flight in a single session")
            self.start = True
        if not self.start:
            return
        if any(msg in line for msg in ("closing savers", "replaced by", "watching:", "cannot renew")):
            raise SystemExit("Watcher or flight changed during the check")
        stamp = datetime.fromisoformat(line[:19])
        view = re.search(r"viewers (\S+) apps=(\S+)", line)
        if view:
            session, total = view.groups()
            if total == "unknown" or self.session not in (None, session):
                raise SystemExit("Ambiguous viewer state")
            new = int(total)
            if self.count is None and new != (2 if self.pair else 1):
                raise SystemExit("Unexpected starting viewer count")
            if new == 1 and self.count == 2:
                self.single = stamp
            if new == 0:
                if self.pair and (self.single is None or (stamp - self.single).total_seconds() < 10):
                    raise SystemExit("Keep one viewer attached for at least ten seconds")
                if self.zero:
                    raise SystemExit("Repeated disconnect")
                self.zero = stamp
            elif self.zero and not self.block:
                raise SystemExit("Viewer returned before the pause")
            self.session, self.count = session, new
        if "requesting pause for " in line:
            if self.count != 0 or self.block or (stamp - self.zero).total_seconds() < 10:
                raise SystemExit("Unexpected or early pause")
            self.block = line.split()[-1]
        if "releasing pause for " in line:
            if not self.count or line.split()[-1] != self.block:
                raise SystemExit("Unexpected resume")
            self.released = True


def monitor(log, exe, pair, timeout):
    if list(processes()) or list(log.parent.glob("pause-*")):
        raise SystemExit("Dismiss existing flights and check for stale pause files first")
    end = time.monotonic() + timeout
    cycle = Cycle(pair)
    pid = before = held = resumed = None
    announced = False
    active = paused = False
    active_pct = paused_pct = 0.0
    with log.open(encoding="utf-8") as stream:
        stream.seek(0, 2)
        print("Waiting for one new idle flight. Leave the host idle.", flush=True)
        while time.monotonic() < end:
            for line in stream:
                cycle.event(line.rstrip())
            if cycle.start:
                rows = list(processes())
                if not rows and pid is None:
                    time.sleep(0.5)
                    continue
                if len(rows) != 1 or rows[0][1] != exe or pid not in (None, rows[0][0]):
                    raise SystemExit("Wrong executable, multiple flights or PID changed")
                pid, _, cpu = rows[0]
                now = time.monotonic()
                leases = list(log.parent.glob("pause-*"))
                if not cycle.block:
                    if pair and cycle.count == 2 and not announced:
                        print("Two viewers. Disconnect one and leave the other connected.", flush=True)
                        announced = True
                    if leases:
                        raise SystemExit("Unexpected pause file")
                    if cycle.count == 1 and before is None:
                        before = now, cpu
                    if before and not active and now - before[0] >= (11 if pair else 3):
                        active_pct = 100 * (cpu - before[1]) / (now - before[0])
                        if cycle.count != 1 or active_pct <= 1:
                            raise SystemExit("No single-viewer rendering evidence")
                        active = True
                        print("Active. Disconnect the last viewer and wait for the resume prompt.", flush=True)
                elif not cycle.released:
                    if not active or len(leases) != 1:
                        raise SystemExit("Missing active sample or pause file")
                    if held is None:
                        held = now, cpu
                    if not paused and now - held[0] >= 5:
                        elapsed = now - held[0]
                        paused_pct = 100 * (cpu - held[1]) / elapsed
                        if not 0 <= paused_pct < min(5, active_pct / 2):
                            raise SystemExit(f"Unexpected paused CPU {paused_pct:.2f}%")
                        paused = True
                        print(f"Paused CPU {paused_pct:.2f}% of one core over {elapsed:.1f}s. Reconnect now.", flush=True)
                else:
                    if not paused or leases:
                        raise SystemExit("Missing paused sample or leftover pause file")
                    if resumed is None:
                        resumed = now, cpu
                    if now - resumed[0] >= 3:
                        if 100 * (cpu - resumed[1]) / (now - resumed[0]) <= max(1, 2 * paused_pct):
                            raise SystemExit("Insufficient CPU activity after return")
                        print(f"PASS same pinned PID {pid}, pause and resume. Check visible motion separately.")
                        return
            time.sleep(0.5)
    raise SystemExit("Timed out waiting for the idle cycle. Restore any disconnected viewers.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=release.TARGETS)
    parser.add_argument("--log", type=Path)
    parser.add_argument("--two-viewers", action="store_true")
    parser.add_argument("--timeout", type=int, default=240)
    args = parser.parse_args()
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
    monitor(args.log or state / "screensaver/watcher.log", exe, args.two_viewers, args.timeout)


if __name__ == "__main__":
    main()
