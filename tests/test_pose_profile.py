"""Offline checks for the marked flight. Set POSE_WATCH to test the Mac reader."""

from fractions import Fraction
from io import StringIO
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

import pose_movie
from pose_profile import compare, read_samples, spans


def trace(*slots):
    return [dict(ticks=i+1, skies=i+1, batches=i+1, elapsed_us=20000 + 16000*i, pose_us=round(n*1e6/60))
            for i, n in enumerate(slots)]


class PoseProfile(unittest.TestCase):
    def test_spans_use_matching_endpoints_and_include_repeats_and_jumps(self):
        _, steps = compare(trace(0, 1, 2, 3, 4, 5), [
            (50, None), (500, 1), (900500, 1), (1000500, 2), (1001500, None),
            (2010500, 4), (3500500, 4), (4000500, None)])
        self.assertEqual(spans(steps),
                         "sender_span_ms=48.000 sample_span_ms=2010.000 span_delta_ms=1962.000 "
                         "sample_max_ms=1010.000 sample_gt_1s=1 unreadable=1 unseen=1")

    def test_repeat_skip_and_unreadable_are_different(self):
        samples = read_samples(StringIO(
            "sample_us,pose\n5000,?\n10000,0\n25000,0\n51000,1\n59000,3\n90000,5\n"
            "94000,?\n123000,7\n160000,10\n170000,10\n200000,?\n"
        ))
        totals, steps = compare(trace(0, 1, 3, 4, 5, 6, 7, 9, 10, 11), samples)
        self.assertEqual(totals, dict(sent=10, observed=6, first=0, last=10, before=0, after=1,
                                      outside_unknown=2, trailing_repeats=1))
        self.assertEqual([s["kind"] for s in steps],
                         ["consecutive", "sender-skip", "unsampled", "unknown", "both"])
        self.assertEqual([s["skipped"] for s in steps], [0, 1, 0, 0, 1])
        self.assertEqual([s["unseen"] for s in steps], [0, 0, 1, 1, 1])
        self.assertEqual((steps[0]["repeats"], steps[0]["sample_ms"], steps[0]["sender_ms"]), (1, 41, 16))
        self.assertEqual((steps[3]["unreadable"], steps[3]["sender_ms"]), (1, 32))
        self.assertEqual((steps[2]["sender_ms"], steps[2]["max_send_ms"], steps[2]["max_tick"]), (32, 16, 4))

    def test_a_queued_pose_can_advance_one_step_before_the_camera_catches_up(self):
        rows = trace(0, 1, 4, 5)
        for row, us in zip(rows, [20000, 76000, 86000, 103000]):
            row["elapsed_us"] = us
        _, steps = compare(rows, [(500, 0), (58000, 1), (87000, 5)])
        self.assertEqual((steps[0]["kind"], steps[0]["max_send_ms"]), ("consecutive", 56))
        self.assertEqual((steps[1]["skipped"], steps[1]["unseen"]), (2, 1))
        self.assertEqual((steps[1]["sender_ms"], steps[1]["max_send_ms"], steps[1]["max_tick"]), (27, 17, 4))

    def test_incomplete_or_inconsistent_samples_cannot_explain_a_pause(self):
        for samples in ([], [(1, None)], [(1, 0), (2, 0)], [(2, 0), (1, 1)],
                        [(1, 0), (1, 1)], [(1, 1), (2, 0)], [(1, 0), (2, 2)]):
            with self.subTest(samples=samples), self.assertRaises(ValueError):
                compare(trace(0, 1, 3), samples)

    def test_resize_only_batch_does_not_count_as_a_new_pose(self):
        start, end = trace(0, 1)
        rows = [start, dict(start, ticks=2, batches=2, elapsed_us=27000), dict(end, ticks=3, batches=3)]
        totals, steps = compare(rows, [(500, 0), (700, 0), (900, 1)])
        self.assertEqual((totals["sent"], steps[0]["sender_ms"], steps[0]["max_tick"]), (2, 16, 3))
        rows[2]["batches"] = 2
        with self.assertRaises(ValueError):
            compare(rows, [(500, 0), (900, 1)])


def fixture(number, cell=3, damage=None):
    """A marker in a window with margins. Damage one row or both together."""
    check = (17*(number >> 8) + 37*(number & 255)) % 256 ^ 165
    bits = f"{number:016b}{check:08b}"
    window = bytearray(384 * 240)
    for i, bit in enumerate("0" + bits + "0"):
        for row in (1, 2, 3, 4):
            white = row in (1, 4) or (0 < i < 25 and int(bit) == 3-row)
            if i == 7 and row in (damage or ()):
                white = not white
            for y in range(cell):
                pos = (19 + row*cell + y)*384 + 54 + i*cell
                window[pos:pos+cell] = bytes([235 if white else 10]) * cell
    return window


class MovieTimestamps(unittest.TestCase):
    def test_packet_order_edits_and_fractional_clock(self):
        packets = [dict(pts=p, flags=f) for p, f in [(70, "K__"), (91, "___"), (80, "___"), (101, "_D_")]]
        def log(*pairs):
            return [f"[Parsed_showinfo_4 @ 0x10] n: {n} pts: {pts} pts_time: ignored\n".encode()
                    for n, pts in pairs]
        unit = Fraction(1, 600)
        correct = log((0, 70), (1, 80), (2, 91))
        self.assertEqual(pose_movie.timestamps(packets, correct, unit), [0, 16667, 35000])
        for bad in ([], correct[:-1], log((0, 70), (1, 81), (2, 91)), log((1, 70), (2, 80), (3, 91)),
                    correct + log((3, 101))):
            with self.subTest(output=bad), self.assertRaises(ValueError):
                pose_movie.timestamps(packets, bad, unit)
        with self.assertRaises(ValueError):
            pose_movie.timestamps([packets[0]] * 2, log((0, 70), (1, 70)), unit)


@unittest.skipUnless(os.getenv("POSE_WATCH"), "set POSE_WATCH to the compiled Swift reader")
class WindowReader(unittest.TestCase):
    @unittest.skipUnless(shutil.which("ffmpeg") and shutil.which("ffprobe"), "requires FFmpeg")
    def test_variable_frame_rate_movie_keeps_original_times_and_damage(self):
        frames = [fixture(0), fixture(0), fixture(1), fixture(2, damage=(2,)), fixture(4)]
        with tempfile.TemporaryDirectory() as tmp:
            movie = Path(tmp) / "marked sample.mov"
            subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-f", "rawvideo", "-pix_fmt", "gray",
                            "-s:v", "384x240", "-r", "1000", "-i", "pipe:0",
                            "-vf", r"setpts=17*N+93*gte(N\,2),pad=384:640:0:50",
                            "-fps_mode", "passthrough", "-enc_time_base", "1:1000", "-c:v", "png", movie],
                           input=b"".join(frames), check=True, timeout=10)
            numbers = list(pose_movie.samples(movie, Path(os.environ["POSE_WATCH"])))
        self.assertEqual(numbers, [(0, "0"), (17000, "0"), (127000, "1"), (144000, "?"), (161000, "4")])

    def test_known_ids_and_corruption(self):
        frames = [fixture(n, cell) for n, cell in ((0, 3), (0, 3), (2, 4), (605, 3), (65535, 5))]
        frames.extend([fixture(0, damage=(2,)), fixture(0, damage=(2, 3)), fixture(1, 1), bytes(384*240)])
        result = subprocess.check_output([os.environ["POSE_WATCH"], "--decode"], input=b"".join(frames))
        self.assertEqual(result.splitlines(), b"0 0 2 605 65535 ? ? ? ?".split())


if __name__ == "__main__":
    unittest.main()
