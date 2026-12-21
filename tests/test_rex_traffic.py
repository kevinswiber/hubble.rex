"""Offline checks for the optional Mac network diagnostic."""
import io
import json
import sys
import unittest
from unittest.mock import patch

import rex_traffic as meter


class Traffic(unittest.TestCase):
    def test_process_columns_and_exact_pid(self):
        raw = (",bytes_in,bytes_out,\n"
               "rex-net-tailsca.123,111,222,\n"
               "rex-net-tailsca.23,789,12345678912,\n")
        self.assertEqual(meter.counters(raw, 23), (789, 12345678912))
        timed = "time,,bytes_out,bytes_in,\n02:30:04.000,rex-net-tailsca.23,94,49,\n"
        self.assertEqual(meter.counters(timed, 23), (49, 94))
        for sample in (raw.splitlines()[0], raw + raw, raw.replace("789,", "-1,")):
            with self.assertRaises(ValueError):
                meter.counters(sample, 23)

    def test_raw_deltas_and_decimal_megabits(self):
        a = (2.0, 30, 40)
        self.assertEqual(meter.interval(a, (4.0, 53, 1_000_040)),
                         "seconds=2.000 bytes_in=23 bytes_out=1000000 out_mbps=4.000")
        for b in ((3, 29, 50), (4, 35, 30), (2, 34, 40)):
            with self.assertRaises(ValueError):
                meter.interval(a, b)

    def test_one_line_buffered_reader_owns_its_input_and_stops(self):
        raw = "time,,bytes_in,bytes_out,\n03:04:05,rex-net-tailsca.23,55,61,\n"
        with patch.object(meter.subprocess, "Popen") as spawn:
            monitor = spawn.return_value.__enter__.return_value
            monitor.stdout = io.StringIO(raw + raw)
            with meter.samples(23) as take:
                self.assertEqual(take()[1:], (55, 61))
                self.assertEqual(take()[1:], (55, 61))
                with self.assertRaisesRegex(ValueError, "ended"):
                    take()
            spawn.assert_called_once()
            self.assertEqual(spawn.call_args.kwargs["stdin"], meter.subprocess.PIPE)
            self.assertEqual(spawn.call_args.kwargs["env"]["STDBUF1"], "L")
            monitor.terminate.assert_called_once()
            monitor.wait.assert_called_once()

    def test_local_parent_and_app_identity(self):
        status = json.dumps(dict(you=dict(transport="unix"), tailscale=dict(state="running"),
                                 pid=15, instance_id="first"))
        app = dict(connection_state="connected", info=dict(kind="app"),
                   principal=dict(transport="tailscale"), client_id="one")
        clients = [app, dict(app, client_id="two", principal=dict(transport="unix")),
                   dict(app, client_id="three", connection_state="disconnected"), {}]
        with patch.object(meter, "read", side_effect=[status, "67", "15 now", json.dumps(dict(clients=clients))]):
            self.assertEqual(meter.helper(), meter.Helper("first", 67, "15 now", frozenset({"one"})))
        for replies in ([status, "67", "16 now"], [status, "67\n68"], [status.replace("unix", "tailscale")]):
            with patch.object(meter, "read", side_effect=replies), self.assertRaises(ValueError):
                meter.helper()

    def test_command_keeps_the_same_view_unless_overridden(self):
        self.assertEqual(meter.flight([])[1:], [
            "scene=pass", "mode=filtered", "format=auto", "scale=0.375", "fps=60", "seconds=24.3", "--stats"])
        changed = meter.flight(["format=png", "mbps=24", "seconds=48"])
        self.assertNotIn("seconds=24.3", changed)
        self.assertIn("seconds=48", changed)
        self.assertNotIn("format=auto", changed)
        self.assertIn("format=png", changed)
        self.assertIn("mbps=24", changed)
        with self.assertRaises(ValueError):
            meter.flight(["--trace"])

    def test_brackets_exit_and_keeps_the_busiest_second(self):
        take = iter([(2, 50, 1_000_030), (3, 55, 1_500_030), (4, 57, 1_500_130)]).__next__
        self.assertEqual(meter.flight_intervals(take, (1, 47, 30), 2.4), [
            ("flight", "seconds=2.000 bytes_in=8 bytes_out=1500000 out_mbps=6.000 peak_out_mbps=8.000"),
            ("after ", "seconds=1.000 bytes_in=2 bytes_out=100 out_mbps=0.001")])
        # Both final totals exceed the start even when a middle sample falls.
        for bad in ((3, 10, 30), (3, 35, 10), (2.1, 35, 30), (4, 35, 30)):
            take = iter([(2, 20, 20), bad, (5, 100, 100)]).__next__
            with self.assertRaisesRegex(ValueError, "sample"):
                meter.flight_intervals(take, (1, 0, 0), 2.4)

    def test_only_compare_complete_stable_flights(self):
        report = b"batches=101 resizes=0 limit_reached=1 format=shm\n"
        meter.check_report(report)
        for bad in (b"", report.replace(b"101", b"0"), report.replace(b"resizes=0", b"resizes=2"),
                    report.replace(b"limit_reached=1", b"limit_reached=0")):
            with self.assertRaises(ValueError):
                meter.check_report(bad)

    def test_idle_check_rejects_a_replaced_connection_without_running_the_saver(self):
        a = meter.Helper("id", 42, "now", frozenset({"a"}))
        b = meter.Helper("id", 42, "now", frozenset({"b"}))
        for endpoint in (a, b):
            output = io.StringIO()
            with patch.object(sys, "platform", "darwin"), patch.object(sys, "argv", ["meter", "--check"]), \
                    patch.object(sys, "stdout", output), patch.object(meter, "samples") as samples, \
                    patch.object(meter, "helper", side_effect=[a, endpoint]), \
                    patch.object(meter.subprocess, "run") as run:
                samples.return_value.__enter__.return_value.side_effect = [(1, 40, 50), (2, 42, 56)]
                if endpoint == a:
                    meter.main()
                    self.assertIn("before seconds=1.000 bytes_in=2 bytes_out=6", output.getvalue())
                else:
                    with self.assertRaisesRegex(ValueError, "changed"):
                        meter.main()
                    self.assertNotIn("bytes_out", output.getvalue())
                run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
