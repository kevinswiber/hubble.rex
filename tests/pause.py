"""Exercise the release binary's pause contract in a private POSIX terminal."""
import csv
import fcntl
import os
from pathlib import Path
import pty
import select
import signal
import struct
import subprocess
import tempfile
import termios
import time

EXE = Path(__file__).resolve().parents[1] / "rust/target/release/hubble-hd"
END = b"\x1b[?2026l"


def drain(fd, seconds):
    data = bytearray()
    end = time.monotonic() + seconds
    while select.select([fd], [], [], max(0, end - time.monotonic()))[0]:
        data.extend(os.read(fd, 65536))
        if time.monotonic() >= end:
            break
    return data


def check(folder):
    marker = folder / "pause"
    master, slave = pty.openpty()
    before = termios.tcgetattr(slave)
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 640, 384))
        with (folder / "trace").open("w+") as trace:
            proc = subprocess.Popen(
                [EXE, "scene=field", "seed=3", "trust=1", "format=png8", "fps=30", "--trace"],
                env=dict(os.environ, SCREENSAVER_PAUSE_FILE=str(marker)),
                stdin=slave, stdout=slave, stderr=trace,
            )
            try:
                assert END in drain(master, 1)
                marker.touch()
                drain(master, 0.5)
                fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 20, 60, 480, 320))
                # This child does not own the PTY's foreground process group.
                proc.send_signal(signal.SIGWINCH)
                assert not drain(master, 1), "output while paused"
                marker.unlink()
                assert END in drain(master, 0.8), "no resumed placement"
                marker.touch()
                drain(master, 0.5)
                assert not drain(master, 0.3)
                os.write(master, b"x")
                tail = drain(master, 0.5)
                assert proc.wait(timeout=2) == 0 and b"\x1b[?1049l" in tail
                assert termios.tcgetattr(slave) == before
                trace.seek(0)
                rows = list(csv.DictReader(trace))
                assert (rows[0]["width"], rows[0]["height"]) == ("640", "384")
                resized = [r for r in rows if (r["width"], r["height"]) == ("480", "320")]
                assert resized and int(resized[-1]["uploads"]) > int(resized[0]["uploads"]), "no new-size uploads"
                poses = [int(row["pose_us"]) for row in rows]
                assert max(b - a for a, b in zip(poses, poses[1:])) < 250_000, "camera jumped"
                print("PASS held output, resized camera, key dismissal and terminal restoration")
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait()
    finally:
        os.close(master)
        os.close(slave)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        check(Path(directory))
