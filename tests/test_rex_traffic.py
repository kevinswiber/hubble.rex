"""Offline checks for the optional Mac network diagnostic."""
from dataclasses import replace
from datetime import datetime
import io
import json
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import rex_traffic as meter


def listing(second):
    stamp = int(datetime(2026, 12, 21, 15, 10, second).timestamp())
    return stamp, stamp


BEFORE = "2026/12/21 15:10:00 INFO  before"
AFTER = "2026/12/21 15:10:45 INFO  after"


class Traffic(unittest.TestCase):
    def test_only_successful_tailscale_requests_between_local_markers(self):
        header = '2026/12/21 15:10:02 INFO  control request complete command="rex server run" '
        a, b = [header + f'listener=unix request_id={i} netapi_method=client.list rpc_status=200' for i in (1, 2)]
        b = b.replace('15:10:02', '15:10:44')
        data = (header + 'node="private phone" listener=tailscale request_id=3 '
                'netapi_method=data.connect block_id=block:one rpc_status=200')
        records = [data, a, data, data.replace("one ", "two "), data.replace("private", "other"),
                   data.replace("200", "400"), data.replace("tailscale", "unix"),
                   data.replace("id=3", "id=4"), b, data]
        start, end = listing(2), listing(44)
        self.assertEqual(meter.stream_counts([BEFORE, *records, AFTER], start, end), (4, 2))
        self.assertEqual(meter.stream_counts([BEFORE, a, b, AFTER], start, end), (0, 0))
        # A call can straddle a second. Use actual record order within the
        # boundary seconds and ignore unrelated calls outside both windows.
        early = a.replace("15:10:02", "15:10:00")
        late = b.replace("15:10:44", "15:10:45")
        last = data.replace("15:10:02", "15:10:44")
        self.assertEqual(meter.stream_counts([early, data, a, data, last, b, last, late],
                                             (start[0]-1, start[1]), end), (2, 2))
        for invalid in ([], [early, b], [a, late], [b, a], [a, a, b], [a, b, b.replace("id=2", "id=8")],
                        [a, data.replace("block_id", "unknown"), b], [a, data.replace("rpc_status", "unknown"), b]):
            with self.subTest(records=invalid), self.assertRaises(ValueError):
                meter.stream_counts([BEFORE, *invalid, AFTER], start, end)
        # Another caller's request is the only visible one after truncation
        # or before the last record arrives. Neither can prove zero requests.
        for clipped in ([a.replace("id=1", "id=7"), b, AFTER], [BEFORE, a, b.replace("id=2", "id=7")]):
            with self.assertRaisesRegex(ValueError, "boundary seconds"):
                meter.stream_counts(clipped, start, end)
        for invalid in ((), (start[0]+1, start[0]), (start[0], start[0]+6)):
            with self.assertRaises(ValueError):
                meter.stream_counts([a, b], invalid, end)
        with self.assertRaises(ValueError):
            meter.stream_counts([a, b], end, start)

    def test_observed_rates_use_elapsed_time_and_only_complete_groups(self):
        rows = iter((0.9 * i, 0, (i + max(i - 10, 0)) * 900_000) for i in range(1, 23))
        windows = meter.flight_intervals(rows.__next__, (0, 0, 0), 18.2, observe=True)
        self.assertEqual(windows[-1], ("out_mbps_per_10_samples", "8.0 16.0"))
        self.assertIn("seconds=18.900", windows[0][1])

    def test_tail_begins_after_exit_bracket_and_keeps_late_traffic_out_of_peak(self):
        rows = iter([(1, 2, 1000), (2, 4, 2000), (2.75, 6, 752000), (4, 8, 752000), (5, 10, 752125)])
        result = meter.flight_intervals(rows.__next__, (0, 0, 0), 1.5, observe=True, after=3)
        self.assertEqual(result, [
            ("flight", "seconds=2.000 bytes_in=4 bytes_out=2000 out_mbps=0.008 peak_out_mbps=0.008"),
            ("after ", "seconds=3.000 bytes_in=6 bytes_out=750125 out_mbps=2.000"),
            ("after_out_mbps_per_sample", "8.000 0.000 0.001")])
        # A good final total cannot rescue a reset in the middle of the tail.
        bad = iter([(1, 2, 10), (2, 4, 20), (3, 6, 15), (4, 8, 50)])
        with self.assertRaisesRegex(ValueError, "sample"):
            meter.flight_intervals(bad.__next__, (0, 0, 0), 1, after=3)

    def test_invalid_tail_options_fail_before_connecting(self):
        for options in (["--after", "0"], ["--after", "121"], ["--check", "--after", "2"]):
            with self.subTest(options=options), patch.object(sys, "platform", "darwin"), \
                    patch.object(sys, "argv", ["meter", *options]), patch.object(sys, "stderr", io.StringIO()), \
                    patch.object(meter, "helper") as helper, self.assertRaises(SystemExit) as failure:
                meter.main()
            self.assertEqual(failure.exception.code, 2)
            helper.assert_not_called()

    def test_optional_log_failures_keep_the_counters_and_never_report_zero(self):
        target = meter.Helper("server", 42, "now", frozenset(), "unix:///private/socket", listed=listing(2))
        error = subprocess.CalledProcessError(1, ["rex", "server", "logs", "--lines", "4096"])
        for logs, reason in (([error], "server log unavailable"),
                             (["rotated"], "incomplete or ambiguous log window")):
            output = io.StringIO()
            with patch.object(sys, "platform", "darwin"), patch.object(sys, "argv", ["meter", "--observe", "--check"]), \
                    patch.object(sys, "stdout", output), patch.object(meter, "samples") as samples, \
                    patch.object(meter, "helper", side_effect=[target, replace(target, listed=listing(44))]), \
                    patch.object(meter, "read", side_effect=['{"instance_id":"server"}', *logs]) as read:
                samples.return_value.__enter__.return_value.side_effect = [(1, 0, 1), (2, 0, 5)]
                meter.main()
                self.assertEqual(read.call_args.args, (*meter.REX, "-S", target.endpoint, "server", "logs",
                                                       "--lines", "4096"))
            self.assertIn(f"data_connects=unknown ({reason})", output.getvalue())
            self.assertIn("bytes_out=4", output.getvalue())
            self.assertNotIn("private", output.getvalue())

    def test_local_status_log_survives_unavailable_log_command_but_rejects_rotation(self):
        header = "2026/12/21 15:10:02 INFO  control request complete rpc_status=200 request_id="
        client = " listener=unix netapi_method=client.list\n"
        with tempfile.TemporaryDirectory() as directory, \
                patch.object(meter, "read", return_value='{"instance_id":"server"}') as read:
            path = meter.Path(directory) / "server.log"
            target = meter.Helper("server", 42, "now", frozenset(), "unix:///private/socket", str(path), listing(2))
            final = replace(target, listed=listing(44))
            path.write_text(BEFORE + "x" * 80_000 + "\n")
            # Neither boundary had to be visible when the first call returned.
            with path.open("a") as stream:
                stream.write(header + "1" + client)
                stream.write(header + "2 listener=tailscale netapi_method=data.connect node=phone block_id=a\n")
                stream.write(header.replace("15:10:02", "15:10:44") + "3" + client)
                stream.write(AFTER + "\n")
            self.assertEqual(meter.stream_report(target, final), ("Tailscale data_connects=1 max_per_node_block=1", False))
            path.write_text(header.replace("15:10:02", "15:10:44") + "4" + client)
            self.assertIn("unknown", meter.stream_report(target, final)[0])
            self.assertTrue(all(c.args[-3:] == ("server", "status", "--json") for c in read.call_args_list))

    def test_boundary_wait_is_outside_measurement_and_rejects_changed_server(self):
        target = meter.Helper("server", 42, "now", frozenset(), "unix:///private/socket", listed=listing(2))
        final = replace(target, listed=listing(44))
        with patch.object(meter.time, "time", return_value=final.listed[1]+0.25), \
                patch.object(meter.time, "sleep") as wait, patch.object(meter, "server_log") as logs, \
                patch.object(meter, "read", return_value='{"instance_id":"other","log_path":"/wrong.log"}') as read:
            self.assertEqual(meter.stream_report(target, final),
                             ("Tailscale data_connects=unknown (server log unavailable)", False))
            wait.assert_called_once_with(0.75)
            read.assert_called_once()
            self.assertEqual(read.call_args.args, (*meter.REX, "-S", target.endpoint, "server", "status", "--json"))
            logs.assert_not_called()

    def test_pane_state_directory_can_hide_the_mac_server_log(self):
        target = meter.Helper("server", 42, "now", frozenset(), "unix:///private/socket", listed=listing(2))
        line = ("2026/12/21 15:10:{} INFO  control request complete listener=unix "
                "request_id={} rpc_status=200 netapi_method=client.list")
        shell = {"XDG_STATE_HOME": "/private/shell", "HOME": "/private/home"}
        with tempfile.TemporaryDirectory() as directory, patch.dict(meter.os.environ, shell, clear=True):
            path = meter.Path(directory) / "server.log"
            path.write_text("\n".join((BEFORE, line.format("02", 1), line.format("44", 2), AFTER)))
            status = json.dumps(dict(instance_id="server", log_path=str(path)))
            with patch.object(meter.subprocess, "check_output", return_value=status) as run:
                self.assertEqual(meter.stream_report(target, replace(target, listed=listing(44))),
                                 ("Tailscale data_connects=0 max_per_node_block=0", True))
                run.assert_called_once()
                self.assertEqual(run.call_args.args[0], (*meter.REX, "-S", target.endpoint, "server", "status", "--json"))
                self.assertEqual(run.call_args.kwargs["env"], {"HOME": "/private/home"})
            # A server with a working custom state directory keeps it.
            custom = replace(target, log_path=str(path))
            with patch.object(meter.subprocess, "check_output", return_value='{"instance_id":"server"}') as run:
                self.assertTrue(meter.stream_report(custom, replace(custom, listed=listing(44)))[1])
                self.assertEqual(run.call_args.kwargs["env"], shell)
            self.assertEqual(dict(meter.os.environ), shell)

    def test_malformed_recovered_path_does_not_abort_traffic_reporting(self):
        target = meter.Helper("server", 42, "now", frozenset(), "unix:///private/socket", listed=listing(2))
        with patch.object(meter, "read", return_value='{"instance_id":"server","log_path":["private"]}'):
            self.assertEqual(meter.stream_report(target, replace(target, listed=listing(44))),
                             ("Tailscale data_connects=unknown (server log unavailable)", False))

    def test_unreadable_log_falls_back_only_to_the_local_server(self):
        with tempfile.TemporaryDirectory() as directory, patch.object(meter, "read", return_value="local\n") as read:
            path = meter.Path(directory) / "status.log"
            path.touch()
            local = meter.Helper("server", 42, "now", frozenset(), "unix:///private/socket", str(path))
            with patch.object(meter, "log_tail", side_effect=PermissionError("private")):
                self.assertEqual(meter.server_log(local, 64), ["local"])
            read.assert_called_once_with(*meter.REX, "-S", local.endpoint, "server", "logs", "--lines", "64")
            remote = meter.Helper("server", 42, "now", frozenset(), "tcp://remote", "relative.log")
            with self.assertRaises(ValueError):
                meter.server_log(remote, 64)
            self.assertEqual(read.call_count, 1)

    def test_observe_retains_resized_flight_as_anonymous_diagnostic_only(self):
        target = meter.Helper("server", 42, "now", frozenset({"private-client"}), listed=listing(2))
        base = "2026/12/21 15:10:02 INFO  control request complete rpc_status=200 request_id="
        a, b = [base + str(i) + " listener=unix netapi_method=client.list" for i in (1, 2)]
        b = b.replace("15:10:02", "15:10:44")
        event = base + "3 listener=tailscale node=private-phone block_id=private-block netapi_method=data.connect"
        output = io.StringIO()
        argv = ["meter", "--observe", "--after", "2", "scene=field", "seconds=10"]
        with patch.object(sys, "platform", "darwin"), patch.object(sys, "argv", argv), \
                patch.object(sys, "stdout", output), patch.object(output, "isatty", return_value=True), \
                patch.object(sys, "stdin") as stdin, patch.object(sys, "stderr") as stderr, \
                patch.object(meter, "samples") as samples, \
                patch.object(meter, "helper", side_effect=[target, replace(target, listed=listing(44))]), \
                patch.object(meter, "server_log", return_value=[BEFORE, a, event, b, AFTER]) as logs, \
                patch.object(meter.time, "monotonic", return_value=2.8), patch.object(meter.subprocess, "run") as run:
            stdin.isatty.return_value = True
            samples.return_value.__enter__.return_value.side_effect = [
                (1, 0, 0), (2, 0, 1), (3, 0, 5), (4, 0, 6), (5, 0, 1000006)]
            run.return_value.returncode = 0
            run.return_value.stderr = b"batches=9 limit_reached=1 resizes=2\n"
            meter.main()
            logs.assert_called_once()
            run.assert_called_once_with(meter.flight(argv[4:]), stderr=subprocess.PIPE)
            stderr.buffer.write.assert_called_once_with(run.return_value.stderr)
        text = output.getvalue()
        self.assertIn("data_connects=1 max_per_node_block=1", text)
        self.assertIn("Observation only", text)
        self.assertIn("flight seconds=1.000 bytes_in=0 bytes_out=4", text)
        self.assertIn("after_out_mbps_per_sample 0.000 8.000", text)
        self.assertNotIn("private-", text)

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
        with patch.object(meter, "read", side_effect=[status, "67", "15 now", json.dumps(dict(clients=clients))]), \
                patch.object(meter.time, "time", side_effect=[100.99, 101.01]):
            observed = meter.helper()
            self.assertEqual(observed.listed, (100, 101))
            self.assertEqual(observed, meter.Helper("first", 67, "15 now", frozenset({"one"})))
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
        resized = report.replace(b"resizes=0", b"resizes=2")
        self.assertEqual(meter.check_report(resized, observe=True), 2)
        with self.assertRaises(ValueError):
            meter.check_report(resized)
        for bad in (b"", report.replace(b"101", b"0"), report.replace(b"resizes=0", b""),
                    report.replace(b"limit_reached=1", b"limit_reached=0")):
            with self.assertRaises(ValueError):
                meter.check_report(bad)
            with self.assertRaises(ValueError):
                meter.check_report(bad, observe=True)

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
