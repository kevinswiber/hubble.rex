"""Regression checks for camera time and completion time in Hubble traces."""

from io import StringIO
import unittest

from flight_profile import GAP_COLUMNS, batch_gaps, read_trace, scheduled_ticks, summarize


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


class CameraTime(unittest.TestCase):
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

    def test_fresh_rate_excludes_startup_and_empty_ticks_at_the_end(self):
        rows = trace()
        rows.append(dict(rows[-1], elapsed_us=100000))
        result = summarize(rows, check_poses=(60, 1))
        self.assertEqual(result["updates_s"], 30)
        self.assertAlmostEqual(result["fresh_hz"], 2e6 / (66667 - 10000))
        self.assertIsNone(summarize(rows, .011, .051, check_poses=(60, 1))["fresh_hz"])
        self.assertNotIn("fresh_hz", summarize(rows))


class BatchGaps(unittest.TestCase):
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
