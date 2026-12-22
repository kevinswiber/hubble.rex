"""Check the mobile comparisons without opening any terminal or starting Hubble."""

from contextlib import redirect_stdout
import csv
from io import StringIO
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import placement
from png8_reader import IndexedImages


def trace(delay, width=1219):
    rows = []
    # The third tick reuses a placement. The last fresh gap spans two
    # ticks, but only the last tick contributes to its closing write/wait.
    for i, images in enumerate((0, 1, 1, 2)):
        slot = i * 33333
        rows.append(dict(
            ticks=i+1, scheduled_us=slot, elapsed_us=slot + 2000 + delay * 1000,
            width=width, height=2070, resizes=0, limit_reached=int(i == 3), expired_ticks=0,
            batches=i, skies=images, spirals=images, uploads=images, pose_us=66667 if i == 3 else 0,
            upload_bytes=images * 1000, process_cpu_us=i * 5000, paint_cpu_us=0,
            encode_cpu_us=0, write_cpu_us=0, paint_us=0, encode_us=0,
            write_us=1000 * i, place_wait_us=images * delay * 1000,
            png8_crc32=(-1, 4294967295, 0)[images],
        ))
    return rows


def process(rows):
    buf = StringIO()
    writer = csv.DictWriter(buf, rows[0].keys())
    writer.writeheader()
    writer.writerows(rows)
    return subprocess.CompletedProcess([], 0, stderr=buf.getvalue())


class TerminalImages(unittest.TestCase):
    def test_only_visible_changes_at_one_size_prove_motion(self):
        images = IndexedImages()
        palette = bytes(range(256)) * 3
        images.upload(2, (2, 1), palette, b"ab")
        images.delete(2)
        for image in (2, 3):
            images.upload(image, (2, 1), palette, b"cd")
            images.place(image)
            images.delete(image)
        with self.assertRaisesRegex(ValueError, "different placed images"):
            images.check_motion()
        images.upload(2, (1, 2), palette, b"cd")
        images.place(2)
        with self.assertRaisesRegex(ValueError, "same size"):
            images.check_motion()
        images.upload(3, (2, 1), palette, b"ab")
        images.place(3)
        images.check_motion()

    def test_matching_checksums_require_the_column_and_correct_order(self):
        images = IndexedImages()
        rows = trace(0)
        for image in (2, 3):
            images.upload(image, (1, 1), bytes(range(256)) * 3, bytes([image]))
            images.place(image)
        rows[1]["png8_crc32"] = rows[2]["png8_crc32"] = images.placed[0][1]
        rows[3]["png8_crc32"] = images.placed[1][1]
        images.check_trace(rows)
        images.placed.reverse()
        with self.assertRaisesRegex(ValueError, "checksums differ"):
            images.check_trace(rows)
        for row in rows:
            del row["png8_crc32"]
        with self.assertRaisesRegex(ValueError, "rebuild"):
            images.check_trace(rows)


class Placement(unittest.TestCase):
    def test_marked_ipad_saves_one_private_trace_per_flight(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / "release" / "hubble-hd"
            first = process(trace(0))
            short = trace(0)
            short[-1]["limit_reached"] = 0
            second = process(short)
            with patch.object(placement, "BINARY", binary), redirect_stdout(StringIO()) as out, \
                    patch.object(subprocess, "run", side_effect=[first, second]) as run:
                placement.mark_ipad()
                placement.mark_ipad()
            self.assertEqual(run.call_count, 2)
            for call in run.call_args_list:
                self.assertEqual(call.args[0], [str(binary), *placement.SETTINGS, "crowd=0.5",
                                                "palette=standard", "--overlay", "--mark-poses",
                                                "adaptive=0", "mbps=0", "seconds=30", "format=png8",
                                                "scale=0.2925", "place_ms=0", "--trace"])
            files = list(Path(folder).glob("ipad-*.csv"))
            self.assertCountEqual([p.read_bytes() for p in files], [first.stderr.encode(), second.stderr.encode()])
            for path in files:
                self.assertIn(path.name, out.getvalue())
                self.assertEqual(path.stat().st_mode & 0o077, 0)
            self.assertEqual(out.getvalue().count("Stopped before the timer"), 1)

    def test_failed_marked_flight_does_not_save_an_error_as_a_trace(self):
        failed = subprocess.CompletedProcess([], 2, stderr="unknown option")
        with patch.object(subprocess, "run", return_value=failed), redirect_stdout(StringIO()), \
                patch.object(tempfile, "NamedTemporaryFile") as save:
            with self.assertRaisesRegex(ValueError, "unknown option"):
                placement.mark_ipad()
            save.assert_not_called()

    def test_brief_recoveries_can_hide_below_the_late_threshold(self):
        def frames(first, second):
            return [dict(ticks=i+1, resizes=0, expired_ticks=0, pose_us=pose, elapsed_us=elapsed)
                    for i, (pose, elapsed) in enumerate(zip((0, 33333, 66667), (0, first, first+second)))]

        for a, b, counts in [(44663, 21892, (1, 1, 1)), (52064, 18297, (1, 1, 0)),
                             (41667, 25000, (1, 1, 1)), (50000, 25000, (1, 1, 1)),
                             (41666, 25000, (0, 1, 0)), (50001, 25001, (0, 1, 0)),
                             (21892, 44663, (0, 1, 0))]:
            self.assertEqual(placement.recovery_pairs(frames(a, b)), counts)
        for change in (dict(resizes=1), dict(expired_ticks=1), dict(ticks=4), dict(pose_us=100000)):
            rows = frames(44663, 21892)
            rows[-1].update(change)
            self.assertEqual(placement.recovery_pairs(rows), (0, 0, 0))

    def test_ipad_keeps_pixels_fixed_and_only_changes_placement(self):
        for reverse in (False, True):
            delays = (16, 0) if reverse else (0, 16)
            responses = []
            for delay in delays:
                rows = trace(delay, 1600)
                for row in rows:
                    row.update(height=2160, wake_us=row["scheduled_us"] + 500)
                responses.append(process(rows))
            with patch.object(subprocess, "run", side_effect=responses) as run, redirect_stdout(StringIO()) as out:
                placement.compare(ipad=True, reverse=reverse)
            self.assertEqual(run.call_count, 2)
            for call, delay in zip(run.call_args_list, delays):
                self.assertEqual(call.args[0], [str(placement.BINARY), *placement.SETTINGS, "crowd=0.5",
                                               "palette=standard", "adaptive=0", "mbps=0", "seconds=30",
                                               "format=png8", "scale=0.2925", f"place_ms={delay}", "--trace"])
            for label in ("1600x2160 -> 390x527", "p95 wake error", "delay then catch-up", "matched at 2/2"):
                self.assertIn(label, out.getvalue())

    def test_reports_all_fresh_gaps_and_only_the_last_ticks_work(self):
        result = placement.report(trace(8), 0.21875, 8)
        self.assertIn("first image 43.3 ms (tick 2)  last pose 0.067s  jumps 1", result)
        self.assertIn("2 images  15.000 Hz", result)
        self.assertIn("p95 error 33.333 ms  short 0  late 1", result)
        self.assertIn("mean offset 10.000 ms  longest 66.666 ms", result)
        self.assertIn("write 1.000 ms  placement wait 8.000 ms", result)
        self.assertNotIn("gap split", result)  # Older trace without a wake clock.
        for delay in (0, 8):
            with self.assertRaisesRegex(ValueError, "delay"):
                placement.report(trace(delay), 0.21875, 8 - delay)

    def test_late_fresh_gap_can_include_a_reused_placement(self):
        rows = trace(0)
        for row in rows:
            row["wake_us"] = row["scheduled_us"] + 1000
            row["elapsed_us"] += 3000
        rows[1].update(paint_us=1000, paint_cpu_us=500, encode_us=900, encode_cpu_us=400)
        rows[2].update(paint_us=3000, paint_cpu_us=1000, encode_us=1200, encode_cpu_us=600, write_cpu_us=600)
        rows[3].update(paint_us=41000, paint_cpu_us=7200, encode_us=2210, encode_cpu_us=1400,
                       write_us=5000, write_cpu_us=1100)
        result = placement.report(rows, 0.25, 0)
        self.assertIn("gap split 62.666 ms before wake + 4.000 ms on closing tick", result)
        self.assertIn("closing tick write 3.000 ms", result)
        self.assertIn("wake offset 1.000 ms  closing write CPU 0.500 ms", result)
        self.assertIn("ticks without a fresh image 1  expired in gap 0", result)
        self.assertIn("paint 40.00/6.70  encode 1.31/1.00", result)

    def test_exactly_fifty_ms_does_not_trigger_the_extra_report(self):
        rows = trace(0)
        for row in rows:
            row["wake_us"] = row["scheduled_us"]
        rows[1]["elapsed_us"] = rows[-1]["elapsed_us"] - 50000
        result = placement.report(rows, 0.25, 0)
        self.assertIn("longest 50.000 ms", result)
        self.assertNotIn("gap split", result)

    def test_each_comparison_changes_one_setting_in_both_orders(self):
        for scales, second in [(False, (0.21875, 8)), (True, (0.25, 0))]:
            for reverse in (False, True):
                trials = [(0.21875, 0), second]
                if reverse:
                    trials.reverse()
                runs = [process(trace(delay)) for _, delay in trials]
                with patch.object(subprocess, "run", side_effect=runs) as run, redirect_stdout(StringIO()) as output:
                    placement.compare(reverse, scales)
                self.assertEqual(run.call_count, 2)
                labels = []
                for call, (scale, delay) in zip(run.call_args_list, trials):
                    labels.append(f"scale={scale}  place_ms={delay}")
                    self.assertEqual(call.args[0], [str(placement.BINARY), *placement.SETTINGS, "adaptive=0",
                                                   "mbps=0", "seconds=30", "format=png8",
                                                   f"scale={scale}", f"place_ms={delay}", "--trace"])
                    self.assertEqual(call.kwargs, dict(stderr=subprocess.PIPE, text=True))
                text = output.getvalue()
                self.assertIn("Stable pane 1219x2070", text)
                self.assertLess(text.index(labels[0]), text.index(labels[1]))
                self.assertEqual("297x505" in text, scales)
                self.assertEqual("checksums matched at 2/2" in text, not scales)
                self.assertIn("2 shared poses. Unpaired images 0 / 0.", text)
                self.assertEqual("Mean upload at shared poses" in text, scales)

    def test_control_repeats_the_baseline_and_needs_checksums(self):
        with patch.object(placement, "flight", return_value=trace(0)) as run, redirect_stdout(StringIO()) as output:
            placement.compare(control=True)
        self.assertEqual([a.args for a in run.call_args_list], [(0.21875, 0)] * 2)
        self.assertIn("checksums matched at 2/2", output.getvalue())
        old = trace(0)
        for row in old:
            del row["png8_crc32"]
        with patch.object(placement, "flight", return_value=old) as run, redirect_stdout(StringIO()):
            with self.assertRaisesRegex(ValueError, "rebuild"):
                placement.compare(control=True)
        run.assert_called_once()

    def test_skipped_poses_and_wrong_size_are_unpaired(self):
        a, b = trace(0), trace(8)
        a[2].update(skies=2, pose_us=33333, png8_crc32=4)
        a[3]["skies"] = 3
        result = placement.compare_images(a, b)
        self.assertIn("matched at 2/2", result)
        self.assertIn("Unpaired images 1 / 0", result)
        self.assertIn("Flight 1 only at 0.033s (skipped in the other flight)", result)
        b[1]["height"] = 2205
        b[3]["png8_crc32"] = 123
        result = placement.compare_images(a, b)
        self.assertIn("matched at 0/1", result)
        self.assertIn("Unpaired images 2 / 1", result)
        self.assertIn("Flight 2 only at 0.000s (different pane size)", result)
        self.assertIn("Flight 1 only at 0.033s (skipped in the other flight)", result)
        self.assertIn("First mismatch at camera time 0.067s", result)
        self.assertIn("No shared", placement.compare_images(a, trace(8, width=900)))

    def test_extra_last_image_is_distinct_from_a_skip_during_the_flight(self):
        longer = trace(0)
        longer[-1]["limit_reached"] = 0
        longer.append(dict(longer[-1], ticks=5, scheduled_us=133333, elapsed_us=135333,
                           batches=4, skies=3, spirals=3, uploads=3, upload_bytes=92000,
                           pose_us=100000, png8_crc32=9, limit_reached=1))
        for scales in [False, True]:
            for n, (a, b) in enumerate(((longer, trace(0)), (trace(0), longer)), 1):
                result = placement.compare_images(a, b, compare_bytes=scales)
                self.assertIn(f"Flight {n} only at 0.100s (past the other flight's last pose)", result)
                self.assertEqual("checksums" in result, not scales)
                self.assertEqual("1.00 / 1.00 kB" in result, scales)
                self.assertNotIn("skipped", result)

    def test_older_trace_can_still_compare_coverage_without_claiming_pixel_matches(self):
        old = trace(0)
        for row in old:
            del row["png8_crc32"]
        self.assertEqual(placement.compare_images(trace(8), old), "2 shared poses. Unpaired images 0 / 0.")

    def test_group_unpaired_poses_without_printing_a_line_per_missed_image(self):
        own = {(n * 100000, 1219, 2070): None for n in range(7)}
        other = {(0, 1219, 2070): None, (500000, 1219, 2205): None}
        self.assertEqual(list(placement.unpaired_poses(1, own, other)), [
            "  Flight 1 only at 0.100s, 0.200s, 0.300s and 1 more (skipped in the other flight).",
            "  Flight 1 only at 0.500s (different pane size).",
            "  Flight 1 only at 0.600s (past the other flight's last pose).",
        ])

    def test_scale_costs_exclude_an_expensive_unpaired_image_in_either_order(self):
        a, b = trace(0), trace(0)
        a[2].update(skies=2, uploads=2, pose_us=33333, upload_bytes=91000)
        a[3].update(skies=3, uploads=3, upload_bytes=94000)
        self.assertIn("2.00 / 1.00 kB", placement.compare_images(a, b, compare_bytes=True))
        self.assertIn("1.00 / 2.00 kB", placement.compare_images(b, a, compare_bytes=True))
        for change in [dict(resizes=1), dict(uploads=4)]:
            a[3].update(resizes=0, uploads=3)
            a[3].update(change)
            self.assertNotIn("Mean upload", placement.compare_images(a, b, compare_bytes=True))

    def test_invalid_or_stale_checksum_cannot_create_a_match(self):
        for tick, value in [(0, 0), (1, -2), (1, 2**32), (2, 7), (3, -1)]:
            rows = trace(0)
            rows[tick]["png8_crc32"] = value
            with self.subTest(tick=tick, value=value), redirect_stdout(StringIO()):
                with patch.object(subprocess, "run", return_value=process(rows)) as run:
                    with self.assertRaisesRegex(ValueError, "checksum"):
                        placement.compare(control=True)
                run.assert_called_once()

    def test_counts_fresh_images_per_pane_size_including_a_return_to_the_first(self):
        rows = trace(8)
        rows[2].update(height=2205, resizes=1)
        rows[3].update(resizes=2)
        with patch.object(placement, "flight", side_effect=[trace(0), rows]), redirect_stdout(StringIO()) as output:
            placement.compare()
        immediate, delayed = output.getvalue().split("place_ms=8")
        self.assertIn("resizes=0", immediate)
        self.assertIn("1219x2070 -> 260x441 (2 fresh)", immediate)
        self.assertIn("resizes=2", delayed)
        self.assertEqual(delayed.count("1219x2070 -> 260x441 (1 fresh)"), 2)
        self.assertIn("0.077s pane 1219x2205 -> 252x455 (0 fresh)", delayed)
        self.assertIn("Treat the runs separately", delayed)

    def test_dismissing_the_first_flight_stops_the_pair(self):
        rows = trace(0)
        rows[-1]["limit_reached"] = 0
        with patch.object(subprocess, "run", return_value=process(rows)) as run, redirect_stdout(StringIO()) as output:
            placement.compare()
        run.assert_called_once()
        self.assertIn("Stopped", output.getvalue())

    def test_old_binary_and_failed_child_do_not_start_a_second_flight(self):
        rows = trace(0)
        for row in rows:
            del row["limit_reached"]
        for response in (process(rows), subprocess.CompletedProcess([], 2, stderr="unknown option")):
            with patch.object(subprocess, "run", return_value=response) as run, redirect_stdout(StringIO()):
                with self.assertRaises(ValueError):
                    placement.compare()
            run.assert_called_once()

    def test_resize_or_different_starting_sizes_break_the_match(self):
        same = trace(8)
        same[-1]["resizes"] = 2
        for rows in (same, trace(8, width=1200)):
            with patch.object(placement, "flight", side_effect=[trace(0), rows]), redirect_stdout(StringIO()) as output:
                placement.compare()
            self.assertIn("Treat the runs separately", output.getvalue())


if __name__ == "__main__":
    unittest.main()
