"""Regression checks for camera time and completion time in Hubble traces."""

import unittest

from flight_profile import scheduled_ticks, summarize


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


if __name__ == "__main__":
    unittest.main()
