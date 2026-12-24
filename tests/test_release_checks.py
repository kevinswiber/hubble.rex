"""Offline regression checks for release verification. No Rex, network or host changes."""
import contextlib
import io
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import check_idle
import check_public


class Public(unittest.TestCase):
    def test_history_skips_reused_build(self):
        current = f"v1.0.0 {'a'*12} {'b'*64} {'c'*64}"
        preview = current.replace("v1.0.0", "v1.0.0-preview.1")
        older = f"v0.9.0 {'d'*12} {'e'*64} {'f'*64}"
        with patch.object(Path, "read_text", return_value=current), patch.object(
            check_public.package, "output", side_effect=[current, "one\ntwo\nthree", current, preview, older]
        ):
            _, previous = check_public.pins("v1.0.0", "aarch64-apple-darwin")
        self.assertEqual(previous, older.split())

    def test_refuses_wrong_tag_and_unsafe_pin(self):
        pin = f"v1.0.0 {'a'*12} {'b'*64} {'c'*64}"
        with patch.object(Path, "read_text", return_value=pin), patch.object(
            check_public.package, "output", return_value=pin
        ), self.assertRaisesRegex(SystemExit, "tag"):
            check_public.pins("v2.0.0", "aarch64-apple-darwin")
        with self.assertRaisesRegex(SystemExit, "pin"):
            check_public.parse_pin(pin.replace("c"*64, "../cache"))


class Live(unittest.TestCase):
    def replay(self, *, replace=False, still_busy=False, early=False, mismatch=False):
        # Reproduce the order of the Windows 2 -> 1 -> 0 -> 1 -> 2 cycle.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            log = root / "watcher.log"
            log.write_text("old data\n")
            lease = root / "pause-test"
            exe = root / "hubble-hd"
            tick = 0
            events = {
                1: "idle: started hubble-hd in 1 session(s)",
                2: "viewers session:x apps=2",
                3: "viewers session:x apps=1",
                17: "viewers session:x apps=0",
                26 if early else 27: "requesting pause for block:a",
                35: "viewers session:x apps=1",
                36: "releasing pause for block:" + ("b" if mismatch else "a"),
                37: "viewers session:x apps=2",
            }

            def step(_):
                nonlocal tick
                tick += 1
                if tick in events:
                    with log.open("a") as f:
                        f.write(f"2026-12-23 16:52:{tick:02d} {events[tick]}\n")
                if tick == 27:
                    lease.touch()
                if tick == 36:
                    lease.unlink()

            def processes():
                if tick:
                    cpu = tick / 4 if still_busy or not 27 <= tick < 36 else 6.75
                    yield 2 if replace and tick >= 36 else 1, exe, cpu

            with patch.object(check_idle, "processes", processes), patch.object(
                check_idle.time, "monotonic", lambda: tick
            ), patch.object(check_idle.time, "sleep", step), contextlib.redirect_stdout(io.StringIO()):
                check_idle.monitor(log, exe, True, 45)

    def test_full_cycle(self):
        self.replay()

    def test_detect_false_passes(self):
        for case, error in [("replace", "PID"), ("still_busy", "CPU"), ("early", "early"),
                            ("mismatch", "resume")]:
            with self.subTest(case=case), self.assertRaisesRegex(SystemExit, error):
                self.replay(**{case: True})


if __name__ == "__main__":
    unittest.main()
