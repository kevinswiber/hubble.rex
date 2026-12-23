"""Offline checks for the marked flight. Set POSE_WATCH to test the Mac reader."""

from fractions import Fraction
from io import StringIO
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import pose_movie
from pose_profile import align, compare, max_span_delta, read_samples, repeat_excess, sampled_recoveries, spans


def trace(*slots):
    return [dict(ticks=i+1, skies=i+1, batches=i+1, elapsed_us=20000 + 16000*i, pose_us=round(n*1e6/60))
            for i, n in enumerate(slots)]


class PoseProfile(unittest.TestCase):
    def test_export_preserves_unsampled_sends_but_omits_skips_and_unmatched_ends(self):
        rows = trace(0, 1, 2, 4, 5, 6)
        samples = [(10, None), (50, 1), (60, 1), (75, None), (100, 4),
                   (120, None), (135, 4), (160, 5), (165, 5), (180, None)]
        totals, steps, table = align(rows, iter(samples))
        self.assertEqual(totals["outside_unknown"], 2)
        self.assertEqual(totals["trailing_repeats"], 1)
        self.assertEqual([(s["skipped"], s["unseen"]) for s in steps], [(1, 1), (0, 0)])
        self.assertEqual(table, [
            dict(pose=1, sender_us=0, first_us=0, last_us=10, reads=2, unknown_before=0),
            dict(pose=2, sender_us=16000, first_us=None, last_us=None, reads=0, unknown_before=0),
            dict(pose=4, sender_us=32000, first_us=50, last_us=85, reads=2, unknown_before=1),
            dict(pose=5, sender_us=48000, first_us=110, last_us=115, reads=2, unknown_before=1),
        ])

    def test_csv_only_writes_validated_relative_times(self):
        with tempfile.TemporaryDirectory() as folder:
            sender = Path(folder) / "sender.csv"
            observer = Path(folder) / "observer.csv"
            sender.write_text("ticks,batches,skies,elapsed_us,pose_us\n"
                              "1,1,1,90000,0\n2,2,2,120000,33333\n3,3,3,151000,66667\n")
            observer.write_text("sample_us,pose\n1000,0\n2000,0\n60000,2\n")
            cmd = [sys.executable, "-B", str(Path(__file__).with_name("pose_profile.py")),
                   str(sender), str(observer), "--fps", "30", "--csv"]
            self.assertEqual(subprocess.check_output(cmd, text=True),
                             "pose,sender_us,first_us,last_us,reads,unknown_before\n"
                             "0,0,0,1000,2,0\n1,30000,,,0,0\n2,61000,59000,59000,1,0\n")
            summary = subprocess.check_output([*cmd[:-1], "--summary"], text=True)
            self.assertIn("span_delta_ms=-2.000 ", summary)
            self.assertIn("sample_gap_max_ms=58.000 ", summary)
            self.assertIn("max_span_delta_ms=0.000 delta_poses=-", summary)
            self.assertIn("bracketed_pairs=0 sample_recoveries=0 constant_delay_fits=0 "
                          "max_separation_us=0 separation_pose=-", summary)
            self.assertIn("repeat_checks=1 repeat_excess_gt_period=0 max_repeat_excess_us=0 "
                          "repeat_excess_poses=-", summary)
            report = subprocess.check_output(cmd[:-1], text=True).splitlines()
            step = dict(zip(report[1].split(), report[2].split()))
            self.assertEqual(step["sample_gap_ms"], "58.000")
            self.assertEqual((step["sample_ms"], step["repeat_ms"], step["result"]),
                             ("59.000", "1.000", "unsampled"))
            with observer.open("a") as f:
                f.write("90000,1\n")
            bad = subprocess.run(cmd, text=True, capture_output=True)
            self.assertNotEqual(bad.returncode, 0)
            self.assertIn("backwards", bad.stderr)
            self.assertEqual(bad.stdout, "")

    def test_spans_use_matching_endpoints_and_include_repeats_and_jumps(self):
        _, steps = compare(trace(0, 1, 2, 3, 4, 5), [
            (50, None), (500, 1), (900500, 1), (1000500, 2), (1001500, None),
            (2010500, 4), (3500500, 4), (4000500, None)])
        self.assertEqual(spans(steps),
                         "sender_span_ms=48.000 sample_span_ms=2010.000 span_delta_ms=1962.000 "
                         "sample_max_ms=1010.000 sample_gt_1s=1 "
                         "repeat_max_ms=900.000 repeat_gt_1s=0 unreadable=1 unseen=1 "
                         "sample_gap_max_ms=1009.000")

    def test_sample_gap_counts_repeats_and_unreadable_samples_only_between_matches(self):
        _, steps = compare(trace(0, 1, 2, 3), [
            (0, None), (100000, 0), (160000, 1),
            (180000, 1), (200000, None), (220000, 2),
            (270000, 2), (275000, 2), (280000, 3), (500000, 3), (900000, None)])
        self.assertEqual([s["sample_ms"] for s in steps], [60, 60, 60])
        self.assertEqual([s["sample_gap_ms"] for s in steps], [60, 20, 50])
        self.assertEqual([s["repeat_ms"] for s in steps], [0, 20, 55])
        self.assertIn("sample_gap_max_ms=60.000", spans(steps))

    def test_equally_long_intervals_can_have_different_repeat_spans(self):
        _, steps = compare(trace(0, 1, 2, 3, 4), [
            (50, 0), (2000050, 1), (3000050, 1), (4000050, 2),
            (4010050, None), (5000051, 2), (6000050, 3),
            (6150050, 3), (7850050, 3), (8000050, 4), (11000050, 4)])
        self.assertEqual([s["sample_ms"] for s in steps], [2000] * 4)
        self.assertEqual([s["repeat_ms"] for s in steps], [0, 1000, 1000.001, 1850])
        self.assertEqual(steps[2]["kind"], "unknown")
        self.assertIn("sample_gt_1s=4 repeat_max_ms=1850.000 repeat_gt_1s=2 ", spans(steps))

    def test_sampling_a_steady_sender_can_mimic_a_delay_and_catch_up(self):
        rows = trace(0, 1, 2, 3)
        for row, t in zip(rows, (0, 33333, 66667, 100000)):
            row.update(pose_us=t, elapsed_us=500000 + t)
        # All samples are within 16.8 ms of one another. One falls just
        # before the second change, the next just after the third.
        _, steps, table = align(rows, [(0, 0), (16600, 0), (33434, 1), (50000, 1),
                                      (66633, 1), (83333, 2), (100100, 3)], 30)
        self.assertEqual([step["sample_ms"] for step in steps[1:]], [49.899, 16.767])
        self.assertEqual(sampled_recoveries(table, 30), dict(
            bracketed_pairs=1, sample_recoveries=1, constant_delay_fits=1,
            max_separation_us=0, separation_pose=None))

    def test_all_three_transition_brackets_must_share_one_offset(self):
        rows = trace(0, 1, 2, 3)
        for row, t in zip(rows, (0, 33333, 66667, 100000)):
            row.update(pose_us=t, elapsed_us=500000 + t)
        _, _, table = align(rows, [(0, 0), (30000, 0), (34000, 1), (66000, 1),
                                  (81000, 2), (105000, 2), (106000, 3)], 30)
        # The middle range overlaps both neighbors, but the first ends
        # at 667 us and the last starts at 5000 us.
        self.assertEqual(sampled_recoveries(table, 30), dict(
            bracketed_pairs=1, sample_recoveries=1, constant_delay_fits=0,
            max_separation_us=4333, separation_pose=2))
        table[2]["last_us"] = 100667
        self.assertEqual(sampled_recoveries(table, 30)["constant_delay_fits"], 1)

    def test_brackets_skip_holes_and_scale_thresholds_with_frame_rate(self):
        samples = [(0, 0), (10000, 1), (30834, 2), (43334, 3)]
        _, _, table = align(trace(0, 1, 2, 3), samples)
        self.assertEqual(sampled_recoveries(table, 60)["sample_recoveries"], 1)
        self.assertEqual(sampled_recoveries(table, 30)["sample_recoveries"], 0)
        for i, change in [(0, dict(reads=0, last_us=None)), (2, dict(reads=0, first_us=None)),
                          (1, dict(unknown_before=1)), (3, dict(unknown_before=1)), (3, dict(pose=4))]:
            altered = list(table)
            altered[i] = dict(table[i], **change)
            self.assertEqual(sampled_recoveries(altered, 60)["bracketed_pairs"], 0)

    def test_max_span_delta_finds_a_pause_even_after_catching_up(self):
        # The observer gains 10 ms, loses 30, then gains 30 by the end.
        _, _, table = align(trace(0, 1, 2, 3, 4, 5), [
            (0, 0), (6000, 1), (28000, 2), (68000, 3), (69000, 3), (70000, 5)])
        self.assertEqual(max_span_delta(table), (30000, 1, 3))
        self.assertEqual(max_span_delta(table[:2]), (0, None, None))

    def test_max_span_delta_can_cross_an_unobserved_send(self):
        _, _, table = align(trace(0, 1, 2, 3), [(0, 0), (56000, 2), (72000, 3)])
        self.assertEqual(max_span_delta(table), (24000, 0, 2))

    def test_repeat_excess_counts_all_sends_up_to_the_next_readable_pose(self):
        # The iPad movie sees 680 five times, then 682, then 685. Rebase to zero.
        rows = [dict(ticks=i+1, skies=i+1, batches=i+1, elapsed_us=t, pose_us=round(i*1e6/30))
                for i, t in enumerate([0, 35372, 68971, 101779, 135643, 167493])]
        _, _, table = align(rows, [(0, 0), (16667, 0), (66667, 0), (116667, 0),
                                   (166667, 0), (183334, 2), (200000, 5), (900000, 5)], 30)
        self.assertEqual(sampled_recoveries(table, 30)["bracketed_pairs"], 0)
        self.assertEqual(repeat_excess(table, 30), dict(
            repeat_checks=2, repeat_excess_gt_period=1, max_repeat_excess_us=97696,
            repeat_excess_poses="0..2"))

    def test_repeat_excess_uses_the_last_reading_and_excludes_damaged_spans(self):
        # A gap between two samples alone is not evidence of a repeated frame.
        _, _, table = align(trace(0, 1, 2, 3), [
            (0, 0), (100000, 1), (136000, 1), (180000, 2),
            (190000, None), (500000, 2), (510000, 3)])
        self.assertEqual(repeat_excess(table, 50), dict(
            repeat_checks=2, repeat_excess_gt_period=0, max_repeat_excess_us=20000,
            repeat_excess_poses="1..2"))
        self.assertEqual(repeat_excess(table, 60)["repeat_excess_gt_period"], 1)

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
