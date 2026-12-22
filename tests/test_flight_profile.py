"""Regression checks for camera time and completion time in Hubble traces."""

from io import StringIO
import math
import unittest

from flight_profile import (GAP_COLUMNS, batch_gaps, check_upload_spacing, read_trace,
                            scheduled_ticks, summarize)
from frame_areas import AreaSamples, changed_area


def trace():
    # The second write is late. The last two poses span two ticks even
    # though the writer finishes them only one tick apart.
    return [
        dict(elapsed_us=t, batches=n, skies=n, spirals=n, pose_us=p, upload_bytes=n,
             process_cpu_us=0, paint_cpu_us=0, encode_cpu_us=0, write_cpu_us=0,
             paint_us=0, encode_us=0, write_us=0)
        for t, n, p in [(0, 0, 0), (10000, 1, 0), (20000, 1, 0),
                        (50000, 2, 16667), (66667, 3, 50000)]
    ]


class FrameAreas(unittest.TestCase):
    def test_clipped_tiles_and_multiple_pixels_per_tile(self):
        before = bytes(9 * 5 * 3)
        self.assertFalse(any(changed_area(before, before, 9, 5).values()))
        after = bytearray(before)
        after[-1] = 1
        counts = changed_area(before, after, 9, 5)
        self.assertEqual([counts[k] for k in ("changed_px", "box_px", "area_4", "area_8")], [1, 1, 1, 5])
        after[:3] = b"abc"
        after[3 * 10 + 1] = 1
        counts = changed_area(before, after, 9, 5)
        self.assertEqual([counts[k] for k in ("changed_px", "box_px", "tiles_4", "area_4")], [3, 45, 2, 17])
        self.assertEqual([counts[k] for k in ("tiles_8", "area_8", "tiles_16", "area_64")], [2, 45, 1, 45])
        with self.assertRaises(ValueError):
            changed_area(before, after[:-1], 9, 5)

    def test_compare_only_consecutive_poses_at_sampled_uploads(self):
        samples = AreaSamples()
        pixels = bytearray(3)
        for i in range(62):
            pixels[1] = i
            samples.upload(1, 1, pixels)
        slots = [0, 1, *range(3, 63)]  # missed a pose outside the two pairs
        self.assertEqual([(p["upload_index"], p["slot"], p["changed_px"]) for p in samples.pairs(slots)],
                         [(0, 0, 1), (60, 61, 1)])
        with self.assertRaises(ValueError):
            list(samples.pairs(slots[:-1]))
        slots[-1] += 1
        with self.assertRaises(ValueError):
            list(samples.pairs(slots))


class CameraTime(unittest.TestCase):
    def test_crowd_fade_can_reverse_only_on_placed_images(self):
        header = "ticks,skies,crowd_changes,crowd_fade\n"
        rows = read_trace(StringIO(header + "1,1,1,0\n2,2,1,1000\n3,2,2,1000\n4,3,2,250\n"))
        self.assertEqual(rows[-1]["crowd_fade"], 250)
        for bad in ["1,0,1,10", "1,1,1,1001", "1,1,1,20\n2,1,1,15", "1,1,1,0\n2,2,0,0"]:
            with self.assertRaises(ValueError):
                read_trace(StringIO(header + bad + "\n"))

    def test_round_the_period_before_the_pose(self):
        # 500 * 16,666,667 ns is a half-microsecond tie. By tick 1457,
        # rounding a single 1457/60-second interval is off by one us.
        self.assertEqual(scheduled_ticks([0, 8333334, 24283334], 60, 1), [0, 500, 1457])
        self.assertEqual(scheduled_ticks([0, 10000, 20000], 37, .37), [0, 1, 2])
        for poses in ([16667], [0, 0], [0, 16670], [0, 24283333]):
            with self.subTest(poses=poses), self.assertRaises(ValueError):
                scheduled_ticks(poses, 60, 1)

    def test_windows_count_only_steps_between_new_images(self):
        cases = [(0, 2, 2, 1, 1), (0, .05, 0, 0, 0), (.02, .06, 0, 0, 0),
                 (.01, .06, 1, 0, 1), (.05, 1, 1, 1, 0)]
        for start, end, steps, multi, slow in cases:
            with self.subTest(start=start, end=end):
                result = summarize(trace(), start, end, check_poses=(60, 1))
                self.assertEqual(result["pose_steps"], steps)
                self.assertEqual(result["pose_multi_tick_steps"], multi)
                self.assertEqual(result["sender_gt25"], slow)
                self.assertEqual(result["sender_gt_two_periods"], slow)

    def test_older_traces_still_work_without_the_check(self):
        rows = trace()
        for row in rows:
            del row["pose_us"]
        self.assertEqual(summarize(rows)["worst_ms"], 40)
        with self.assertRaisesRegex(ValueError, "pose_us"):
            summarize(rows, check_poses=(60, 1))

    def test_fresh_interval_error_counts_both_sides_of_a_stall(self):
        # A 20 ms clock. The resize batch at 45 ms reuses the previous
        # image, so the three fresh intervals are 36, 4 and 20 ms.
        rows = [dict(trace()[0], elapsed_us=t, ticks=i+1, batches=i, skies=n, pose_us=(n-1)*20000)
                for i, (t, n) in enumerate([(0, 1), (36000, 2), (40000, 3), (45000, 3), (60000, 4)])]
        result = summarize(rows, check_poses=(50, 1))
        self.assertEqual((result["fresh_short"], result["fresh_late"]), (1, 1))
        self.assertEqual((result["fresh_p95_error_ms"], result["fresh_p99_error_ms"]), (16, 16))
        self.assertEqual(result["fresh_hz"], 50)
        window = summarize(rows, .041, .061, check_poses=(50, 1))
        self.assertIsNone(window["fresh_p95_error_ms"])
        self.assertIsNone(window["fresh_hz"])

    def test_camera_can_jump_even_when_the_sender_is_on_time(self):
        # At speed 0.5 a 20 ms camera step represents 40 ms at the
        # sender. The next equally large step is right for its gap.
        rows = [dict(trace()[0], elapsed_us=t, ticks=i+1, batches=i+1, skies=i+1, pose_us=p)
                for i, (t, p) in enumerate([(0, 0), (22000, 20000), (62000, 40000), (92000, 50000)])]
        result = summarize(rows, check_poses=(50, .5))
        self.assertEqual(result["pose_multi_tick_steps"], 2)
        self.assertEqual((result["motion_ahead"], result["motion_behind"]), (1, 0))
        self.assertEqual(result["motion_error_p95_ms"], 18)
        self.assertEqual(result["motion_peak_end_ms"], 22)
        self.assertEqual((result["motion_peak_step_ms"], result["motion_peak_gap_ms"]), (40, 22))
        # Only count intervals with both endpoints inside the window.
        window = summarize(rows, .022, .093, check_poses=(50, .5))
        self.assertEqual((window["motion_ahead"], window["motion_behind"]), (0, 0))
        self.assertEqual(window["motion_peak_end_ms"], 92)

    def test_camera_error_ignores_repeated_placements_and_keeps_the_first_tie(self):
        rows = [dict(trace()[0], elapsed_us=t, ticks=i+1, batches=i+1, skies=n, pose_us=(n-1)*20000)
                for i, (t, n) in enumerate([(0, 1), (20000, 1), (35000, 2), (40000, 3)])]
        result = summarize(rows, check_poses=(50, 1))
        self.assertEqual((result["motion_ahead"], result["motion_behind"]), (1, 1))
        self.assertEqual(result["motion_peak_end_ms"], 35)
        self.assertEqual(result["motion_peak_gap_ms"], 35)
        window = summarize(rows, 0, .035, check_poses=(50, 1))
        self.assertIsNone(window["motion_error_p95_ms"])
        self.assertIsNone(window["motion_peak_end_ms"])

    def test_fresh_rate_excludes_startup_and_empty_ticks_at_the_end(self):
        rows = trace()
        rows.append(dict(rows[-1], elapsed_us=100000))
        result = summarize(rows, check_poses=(60, 1))
        self.assertEqual(result["updates_s"], 30)
        self.assertAlmostEqual(result["fresh_hz"], 2e6 / (66667 - 10000))
        self.assertIsNone(summarize(rows, .011, .051, check_poses=(60, 1))["fresh_hz"])
        self.assertNotIn("fresh_hz", summarize(rows))

    def test_write_changes_stretch_and_shorten_gaps_even_with_regular_wakes(self):
        # One 9 ms write between 1 ms writes gives successive intervals of
        # 28 and 12 ms at 50 Hz. The canceled 6 ms write doesn't end a gap.
        values = [(10000, 11000, 1000, 1), (30000, 39000, 10000, 2),
                  (40000, 46000, 16000, 2), (50000, 51000, 17000, 3),
                  (70000, 71000, 18000, 4)]
        rows = [dict(trace()[0], wake_us=w, elapsed_us=t, write_us=total, ticks=i+1,
                     skies=n, batches=n, pose_us=(n-1)*20000)
                for i, (w, t, total, n) in enumerate(values)]
        for start, end in [(0, 1), (.038, .052), (.011, .040)]:
            result = summarize(rows, start, end, check_poses=(50, 1))
            self.assertEqual(result["fresh_wake_p95_error_ms"], 0)
            self.assertEqual(result["fresh_p95_error_ms"], 8)
            self.assertEqual(result["fresh_write_change_p95_ms"], 8)
            self.assertEqual(result["fresh_residual_p95_error_ms"], 0)
        one = summarize(rows, .039, .05, check_poses=(50, 1))
        for name in ("fresh_wake_p95_error_ms", "fresh_write_change_p95_ms", "fresh_residual_p95_error_ms"):
            self.assertIsNone(one[name])
            self.assertNotIn(name, summarize(trace(), check_poses=(60, 1)))

    def test_late_wake_can_cancel_a_shorter_write(self):
        rows = [dict(trace()[0], wake_us=w, elapsed_us=t, write_us=total, ticks=i+1,
                     skies=i+1, batches=i+1, pose_us=i*20000)
                for i, (w, t, total) in enumerate([(0, 8000, 8000), (26000, 28000, 10000)])]
        result = summarize(rows, check_poses=(50, 1))
        self.assertEqual(result["fresh_p95_error_ms"], 0)
        self.assertEqual(result["fresh_wake_p95_error_ms"], 6)
        self.assertEqual(result["fresh_write_change_p95_ms"], 6)
        self.assertEqual(result["fresh_residual_p95_error_ms"], 6)


class CappedFlight(unittest.TestCase):
    def rows(self):
        # One placement after resize (tick 3) has no new image or byte cost.
        # At speed 1.5 the camera steps represent 36, 64 and 40 ms.
        values = [(1000, 1800, 90000, 1, 0), (37000, 38000, 180000, 2, 54000),
                  (68000, 68900, 180000, 2, 54000), (100000, 101800, 280000, 3, 150000),
                  (140000, 141100, 370000, 4, 210000)]
        return [dict(trace()[0], wake_us=w, elapsed_us=t, upload_bytes=b, skies=n, pose_us=p,
                     ticks=i+1, batches=i+1, scheduled_us=i*33333333//1000, expired_ticks=0)
                for i, (w, t, b, n, p) in enumerate(values)]

    def test_off_grid_steps_use_speed_and_actual_completion_times(self):
        rows = self.rows()
        with self.assertRaisesRegex(ValueError, "between scheduled ticks"):
            summarize(rows, check_poses=(30, 1.5))
        result = summarize(rows, check_pacing=(30, 1.5, 20))
        self.assertNotIn("pose_multi_tick_steps", result)
        self.assertEqual(result["min_budget_slack_us"], 0)
        self.assertEqual((result["fresh_short"], result["fresh_late"]), (0, 1))
        self.assertEqual((result["fresh_p95_ms"], result["fresh_worst_ms"]), (63.8, 63.8))
        self.assertAlmostEqual(result["motion_error_p95_ms"], .7)
        self.assertAlmostEqual(result["fresh_hz"], 3e6 / (141100 - 1800))

    def test_windows_need_both_endpoints(self):
        rows = self.rows()
        result = summarize(rows, .038, .1411, check_pacing=(30, 1.5, 20))
        self.assertEqual(result["min_budget_slack_us"], 27000)
        self.assertEqual(result["pose_steps"], 1)
        result = summarize(rows, .038, .1, check_pacing=(30, 1.5, 20))
        for key in ("min_budget_slack_us", "motion_error_p95_ms", "fresh_p95_ms", "fresh_worst_ms", "fresh_hz"):
            self.assertIsNone(result[key])

    def test_cancelled_bytes_count_even_if_the_camera_never_advanced(self):
        rows = self.rows()
        # First charge is 28,781 bytes. At 8 Mb/s this costs 28,781 us.
        rows[0].update(wake_us=8220, elapsed_us=9000, upload_bytes=28781, skies=0, batches=0)
        self.assertEqual(check_upload_spacing(rows[:2], 8), -1)
        rows[0]["wake_us"] += 1
        with self.assertRaisesRegex(ValueError, "before budget at tick 2"):
            check_upload_spacing(rows[:2], 8)
        rows[0]["upload_bytes"] = 3000
        self.assertEqual(check_upload_spacing(rows[:2], .5), 37000 - 8221 - 24000)

    def test_reject_invalid_inputs_and_wrong_deadlines(self):
        for args in [(30, 1, 0), (30, 1, math.nan), (30, 1, 1e7), (30, 0, 20), (30.5, 1, 20),
                     (60, 1, 20), (30, 1, 19)]:
            with self.subTest(args=args), self.assertRaises(ValueError):
                summarize(self.rows(), check_pacing=args)
        rows = self.rows()
        rows[-1]["pose_us"] = rows[-2]["pose_us"]
        with self.assertRaisesRegex(ValueError, "did not advance"):
            summarize(rows, check_pacing=(30, 1.5, 20))
        for field in ("shared_bytes", "edits"):
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "inline Filtered"):
                check_upload_spacing([dict(r, **{field: 1}) for r in self.rows()], 20)


class BatchGaps(unittest.TestCase):
    worker_trace = (
        "ticks,scheduled_us,wake_us,elapsed_us,batches,skies,expired_ticks,skipped_ticks,shm_waits,"
        "worker_misses,worker_miss_us,encoded_us,resizes\n"
        "1,0,50,250,1,1,0,0,0,0,0,45,0\n"
        "2,30000,30002,30009,1,1,0,0,0,1,30005,45,0\n"
        "3,60000,60200,61000,2,2,0,0,0,1,30005,31250,0\n"
    )

    def test_signed_end_of_encoding_relative_to_the_missed_poll(self):
        for end, delay in [(31250, 1.245), (30005, 0), (30000, -.005)]:
            rows = read_trace(StringIO(self.worker_trace.replace("31250", str(end))))
            gap, = batch_gaps(rows, 50)
            self.assertEqual((gap["worker_misses"], gap["encoded_after_miss_ms"]), (1, delay))

    def test_ambiguous_poll_and_frame_pairs_have_no_delay_estimate(self):
        twice = self.worker_trace.replace("3,60000,60200,61000,2,2,0,0,0,1,30005,31250,0",
                                         "3,60000,60200,61000,1,1,0,0,0,2,60201,45,0\n"
                                         "4,90000,90002,91000,2,2,0,0,0,2,60201,67000,0")
        for text in (twice, self.worker_trace.replace("31250,0", "31250,1"),
                     self.worker_trace.replace("1,30005", "0,0")):
            gap, = batch_gaps(read_trace(StringIO(text)), 50)
            self.assertIsNone(gap["encoded_after_miss_ms"])

    def test_inconsistent_worker_clock_is_rejected(self):
        for orig, changed in [("30005,45", "30001,45"), ("31250", "61001"), ("30005,45", "30005,70"),
                              ("1,30005,31250", "1,30006,31250"), ("1,30005,45", "2,30005,45")]:
            with self.subTest(changed=changed), self.assertRaisesRegex(ValueError, "worker|encoding"):
                read_trace(StringIO(self.worker_trace.replace(orig, changed)))

    def test_late_wake_and_long_transfer_have_different_splits(self):
        rows = read_trace(StringIO(
            "ticks,scheduled_us,wake_us,elapsed_us,batches,expired_ticks,skipped_ticks,shm_waits,write_us,paint_cpu_us\n"
            "1,0,210,700,0,0,0,0,0,0\n"
            "2,10000,10250,12000,1,0,0,0,500,2000\n"
            "3,40000,41000,42000,2,2,0,0,620,4000\n"
            "4,50000,50500,72000,3,2,0,0,20620,6000\n"
            "5,70000,73000,73000,3,3,0,1,20620,6000\n"
            "6,80000,80950,80950,3,3,1,1,20620,6000\n"
            "7,90000,91000,93000,4,3,1,1,21220,9500\n"
        ))
        late, write, held = batch_gaps(rows, 0)
        self.assertIsNone(late["worker_misses"])
        self.assertIsNone(late["encoded_after_miss_ms"])
        self.assertEqual((late["gap_ms"], late["to_wake_ms"], late["work_ms"]), (30, 29, 1))
        self.assertEqual((late["expired_ticks"], late["wake_offset_ms"], late["write_ms"]), (2, 1, .12))
        self.assertEqual((write["gap_ms"], write["work_ms"], write["write_ms"]), (30, 21.5, 20))
        self.assertIsNone(write["place_wait_ms"])
        for column in ("paint_ms", "encode_ms", "encode_cpu_ms", "write_cpu_ms"):
            self.assertIsNone(write[column])
        for row, wait in zip(rows, (0, 0, 0, 900, 900, 900, 1100)):
            row["place_wait_us"] = wait
        self.assertEqual([g["place_wait_ms"] for g in batch_gaps(rows, 21)], [0, .9])
        for row in rows:
            del row["place_wait_us"]
        self.assertEqual((write["expired_ticks"], write["next_ms"]), (0, 21))
        self.assertEqual((held["empty_ticks"], held["shm_waits"], held["skipped_ticks"]), (2, 1, 1))
        self.assertEqual((held["paint_cpu_ms"], held["next_ms"]), (3.5, None))
        self.assertEqual(list(batch_gaps(rows, 21)), [late, write])
        self.assertEqual(list(batch_gaps(rows, 0, [(.012, .072)])), [late])
        self.assertEqual(list(batch_gaps(rows, 30)), [])

    def test_worker_totals_span_the_gap_but_writes_only_measure_the_final_tick(self):
        rows = read_trace(StringIO(
            "ticks,scheduled_us,wake_us,elapsed_us,batches,expired_ticks,skipped_ticks,shm_waits,"
            "paint_us,paint_cpu_us,encode_us,encode_cpu_us,write_us,write_cpu_us,place_wait_us\n"
            "1,0,500,2000,1,0,0,0,1000,800,200,100,1000,500,0\n"
            "2,20000,20800,30000,1,0,0,0,15000,8000,1200,900,6000,1700,0\n"
            "3,60000,61000,65000,2,1,0,0,22000,14000,2200,1600,8500,2200,900\n"
        ))
        gap, = batch_gaps(rows, 50)
        self.assertEqual(set(gap), set(GAP_COLUMNS))
        self.assertEqual((gap["gap_ms"], gap["to_wake_ms"], gap["work_ms"]), (63, 59, 4))
        self.assertEqual((gap["wake_offset_ms"], gap["empty_ticks"], gap["expired_ticks"]), (1, 1, 1))
        self.assertEqual((gap["paint_ms"], gap["paint_cpu_ms"]), (21, 13.2))
        self.assertEqual((gap["encode_ms"], gap["encode_cpu_ms"]), (2, 1.5))
        self.assertEqual((gap["write_ms"], gap["write_cpu_ms"], gap["place_wait_ms"]), (2.5, .5, .9))

    def test_missing_or_inconsistent_clocks_cannot_explain_a_gap(self):
        with self.assertRaisesRegex(ValueError, "wake_us"):
            list(batch_gaps(trace(), 25))
        for second in ("2,11,10,12", "2,20,21,20", "2,0,1,15"):
            with self.subTest(second=second), self.assertRaisesRegex(ValueError, "clock|wake"):
                read_trace(StringIO("ticks,scheduled_us,wake_us,elapsed_us\n1,0,1,2\n" + second))


if __name__ == "__main__":
    unittest.main()
