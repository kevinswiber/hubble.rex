"""Check the phone comparison without opening any terminal or starting Hubble."""

from contextlib import redirect_stdout
import csv
from io import StringIO
import subprocess
import unittest
from unittest.mock import patch

import placement


def trace(delay, width=1219):
    rows = []
    # The third tick reuses a placement. The last fresh gap spans two
    # ticks, but only the last tick contributes to its closing write/wait.
    for i, images in enumerate((0, 1, 1, 2)):
        slot = i * 33333
        rows.append(dict(
            ticks=i+1, scheduled_us=slot, elapsed_us=slot + 2000 + delay * 1000,
            width=width, height=2070, resizes=0, limit_reached=int(i == 3), expired_ticks=0,
            batches=i, skies=images, spirals=images, pose_us=66667 if i == 3 else 0,
            upload_bytes=images * 1000, process_cpu_us=i * 5000, paint_cpu_us=0,
            encode_cpu_us=0, write_cpu_us=0, paint_us=0, encode_us=0,
            write_us=1000 * i, place_wait_us=images * delay * 1000,
        ))
    return rows


def process(rows):
    buf = StringIO()
    writer = csv.DictWriter(buf, rows[0].keys())
    writer.writeheader()
    writer.writerows(rows)
    return subprocess.CompletedProcess([], 0, stderr=buf.getvalue())


class Placement(unittest.TestCase):
    def test_reports_all_fresh_gaps_and_only_the_last_ticks_work(self):
        result = placement.report(trace(8), 8)
        self.assertIn("2 images  15.000 Hz", result)
        self.assertIn("p95 error 33.333 ms  short 0  late 1", result)
        self.assertIn("mean offset 10.000 ms  longest 66.666 ms", result)
        self.assertIn("write 1.000 ms  placement wait 8.000 ms", result)
        for delay in (0, 8):
            with self.assertRaisesRegex(ValueError, "delay"):
                placement.report(trace(delay), 8 - delay)

    def test_same_settings_in_both_orders(self):
        for order in [(0, 8), (8, 0)]:
            runs = [process(trace(delay)) for delay in order]
            with patch.object(subprocess, "run", side_effect=runs) as run, redirect_stdout(StringIO()) as output:
                placement.compare(reverse=order[0] == 8)
            self.assertEqual(run.call_count, 2)
            for call, delay in zip(run.call_args_list, order):
                self.assertEqual(call.args[0], [str(placement.BINARY), *placement.SETTINGS, f"place_ms={delay}", "--trace"])
                self.assertEqual(call.kwargs, dict(stderr=subprocess.PIPE, text=True))
            self.assertIn("Stable pane 1219x2070", output.getvalue())
            self.assertLess(output.getvalue().index(f"place_ms={order[0]}"), output.getvalue().index(f"place_ms={order[1]}"))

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
