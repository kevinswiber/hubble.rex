"""Exercise the one-pane comparison without an app, a server, or a network."""
from contextlib import nullcontext, redirect_stderr, redirect_stdout
from dataclasses import replace
from io import StringIO
import subprocess
import unittest
from unittest.mock import patch

import phone_handoff as pair
import rex_traffic as meter
from test_placement import process, trace


TARGET = meter.Helper("server", 42, "now", frozenset({"a"}), "unix:///private/server")
OTHER = replace(TARGET, apps=frozenset({"b"}))


def flight(shared=False, width=1219):
    rows = trace(0, width)
    for row in rows:
        row["shm_waits"] = 0
        row["shared_bytes"] = row["skies"] * 800 if shared else 0
        row["batches"] = row["skies"]
        row["scheduled_us"] = (row["ticks"] - 1) * 33_333_333 // 1000
        row["wake_us"] = row["scheduled_us"]
    return rows


def paced(fade=False):
    rows = flight()
    for row in rows:
        row.update(rate_changes=0, skipped_ticks=0, crowd_changes=int(fade and row["ticks"] >= 3), crowd_fade=0)
    # A byte deadline can fall between nominal ticks. The two policies
    # need not visit the same camera positions.
    rows[-1].update(pose_us=66_297 if fade else 66_367, crowd_fade=100 if fade else 0)
    return rows


def samples(total):
    # The last flight sample includes half a second past exit. Before and
    # after counts must stay separate from the outbound bytes per image.
    return nullcontext(iter([
        (0, 100, 1100), (1, 100, 1200), (2, 100, 1200 + total),
        (3, 100, 1500 + total), (4, 100, 1600 + total), (5, 100, 1800 + total),
    ]).__next__)


class Handoff(unittest.TestCase):
    def test_windows_keep_crossing_gaps_skip_replacements_and_include_final_overrun(self):
        rows = [dict(elapsed_us=t, skies=n) for t, n in [
            (0, 0), (30_000, 1), (80_000, 2), (9_940_000, 3), (9_990_000, 3),
            (10_000_000, 4), (10_015_000, 5), (19_980_000, 6), (20_000_000, 7),
            (30_001_000, 8),
        ]]
        header, early, middle, late = pair.sender_windows(rows)
        self.assertIn("First image 30.0 ms", header)
        self.assertIn("0-10s  n=2  p95 error 9826.67 ms  short 0  late 1", early)
        self.assertIn("10-20s  n=3  p95 error 9931.67 ms  short 1  late 2", middle)
        self.assertIn("max 9965.0 ms at 19.980s", middle)
        self.assertIn("20-end  n=2  p95 error 9967.67 ms  short 0  late 1", late)
        self.assertIn("max 10001.0 ms at 30.001s", late)

    def test_windows_distinguish_missing_samples_from_a_regular_cadence(self):
        rows = [dict(elapsed_us=t, skies=n) for n, t in enumerate((0, 50_000, 20_050_000))]
        _, early, middle, late = pair.sender_windows(rows)
        self.assertIn("no gaps ended here", early)
        self.assertIn("no gaps ended here", middle)
        self.assertIn("n=1  p95 error 19966.67 ms  short 0  late 1", late)

    def compare(self, *, reverse=False, visual=False, scales=False, adaptive=False, density=False, focus=None,
                flights=None, helpers=None, quiet=True, outbound=(2001, 1501)):
        outputs = [process(flight()), process(flight(True))] if flights is None else flights
        streams = [samples(n) for n in outbound]
        if reverse:
            outputs.reverse()
            streams.reverse()
        self.output = StringIO()
        with redirect_stdout(self.output), patch.object(meter, "helper", side_effect=helpers or [TARGET] * 3) as helper, \
                patch.object(meter, "samples", side_effect=streams) as counters, \
                patch.object(meter, "stream_report", return_value=("stream result", quiet)) as report, \
                patch.object(pair.time, "monotonic", return_value=1.5), \
                patch.object(pair.time, "sleep") as pause, \
                patch.object(subprocess, "run", side_effect=outputs) as run:
            self.run, self.report = run, report
            self.helper, self.counters, self.pause = helper, counters, pause
            pair.compare(reverse, visual, scales, adaptive, density, focus)
        return self.output.getvalue()

    def test_inline_report_only_counts_known_encoding_times_after_a_miss(self):
        for delta, count in [(-1, 0), (0, 1), (5000, 1), (5001, 0)]:
            rows = flight()
            for i, row in enumerate(rows):
                row.update(skipped_ticks=0, worker_misses=int(i >= 2), worker_miss_us=67000 if i >= 2 else 0,
                           encoded_us=(0, 32000, 32000, 67000 + delta)[i])
            text = self.compare(visual=True, flights=[process(rows), process(flight(True))])
            self.assertIn("Worker misses 1  isolated with a following image 1", text)
            self.assertIn(f"finished encoding 0–5 ms after the check {count}", text)
            self.assertEqual(text.count("Worker misses"), 1)

    def test_same_order_independent_result_and_unchanged_reference(self):
        for reverse in (False, True):
            text = self.compare(reverse=reverse)
            self.assertIn("shared vs inline -25.0% over 2 matched images", text)
            self.assertEqual(text.count("Sender gaps by end time"), 2)
            self.assertIn("PNG8 checksums matched at 2/2", text)
            self.assertIn("helper bytes out per fresh image 1000.5", text)
            self.assertIn("helper bytes out per fresh image 750.5", text)
            self.assertEqual(text.count("p95 wake interval error 33.33 ms"), 2)
            self.assertIn("0.500 s after exit", text)
            self.assertIn("after  seconds=3.000 bytes_in=0 bytes_out=600", text)
            self.assertNotIn("private", text)
            self.assertNotIn("server", text)
            self.report.assert_called_once_with(TARGET, TARGET)
            self.pause.assert_not_called()
            commands = [item.args[0] for item in self.run.call_args_list]
            if reverse:
                commands.reverse()
            inline, shared = commands
            self.assertIn("format=png8", inline)
            self.assertEqual(shared, ["format=shm-png8" if a == "format=png8" else a for a in inline])
            self.assertTrue({"scene=field", "seed=3", "fps=30", "scale=0.25", "seconds=30", "place_ms=0",
                             "mbps=0", "adaptive=0", "--trace"}.issubset(inline))

    def test_scale_pair_keeps_inline_settings_and_compares_camera_times_in_both_orders(self):
        smaller = flight()
        for row in smaller:
            row["upload_bytes"] = 800 * row["skies"]
        smaller[-1]["png8_crc32"] = 12
        for reverse in (False, True):
            text = self.compare(reverse=reverse, scales=True, flights=[process(smaller), process(flight())],
                                outbound=(1500, 2000))
            self.assertIn("0.21875 vs 0.25 -25.0% over 2 matched camera positions", text)
            self.assertNotIn("checksums matched", text)
            self.assertIn("1219x2070 -> 260x441", text)
            self.assertIn("1219x2070 -> 297x505", text)
            self.assertIn("1. png8 scale=" + ("0.25" if reverse else "0.21875"), text)
            self.assertIn(("1.00 / 0.80" if reverse else "0.80 / 1.00") + " kB", text)
            commands = [item.args[0] for item in self.run.call_args_list]
            if reverse:
                commands.reverse()
            small, large = commands
            self.assertTrue({"format=png8", "scale=0.21875", "place_ms=0", "fps=30"}.issubset(small))
            self.assertEqual(large, ["scale=0.25" if a == "scale=0.21875" else a for a in small])

    def test_scale_pair_avoids_misleading_totals(self):
        for change, quiet, reason in [
            ({}, True, "Expected two inline PNG8 sizes"),
            ({"pose_us": 100000}, True, "Camera positions"),
            ({"resizes": 1}, True, "Pane changed"),
            ({"uploads": 3}, True, "counts differ"),
            ({"png8_crc32": 13}, False, "unconfirmed"),
        ]:
            larger = flight()
            larger[-1].update(change)
            text = self.compare(scales=True, quiet=quiet, flights=[process(flight()), process(larger)])
            self.assertIn(reason, text)
            self.assertNotIn("Whole helper bytes out,", text)

    def test_visual_scale_pair_never_queries_the_server(self):
        text = self.compare(visual=True, scales=True, flights=[process(flight()), process(flight())])
        self.assertIn("Traffic unmeasured", text)
        self.assertIn("2 shared poses", text)
        self.assertNotIn("helper bytes", text)
        self.helper.assert_not_called()
        self.report.assert_not_called()
        self.counters.assert_not_called()
        self.pause.assert_called_once_with(3)

    def test_density_changes_only_the_sky_and_keeps_a_fixed_reference(self):
        half = flight()
        half[-1]["png8_crc32"] = 65
        for row in half:
            row["upload_bytes"] = 700 * row["skies"]
        for reverse in (False, True):
            text = self.compare(reverse=reverse, density=True, flights=[process(flight()), process(half)],
                                outbound=(2000, 1500))
            self.assertIn("crowd=0.5 vs crowd=1 -25.0% over 2 matched camera positions", text)
            self.assertIn(("0.70 / 1.00" if reverse else "1.00 / 0.70") + " kB", text)
            self.assertNotIn("crowd=", text.split("Whole Mac Rex")[0])
            self.assertNotIn("checksums matched", text)
            commands = [call.args[0] for call in self.run.call_args_list]
            full, light = reversed(commands) if reverse else commands
            self.assertTrue({"crowd=1", "scale=0.21875", "fps=30", "adaptive=0", "mbps=0",
                             "format=png8", "place_ms=0"}.issubset(full))
            self.assertEqual(light, ["crowd=0.5" if arg == "crowd=1" else arg for arg in full])

    def test_visual_density_checks_the_pictures_without_measuring_traffic(self):
        other = flight()
        other[-1]["png8_crc32"] = 65
        text = self.compare(visual=True, density=True, flights=[process(flight()), process(other)])
        self.assertIn("different skies at matching positions", text)
        self.assertNotIn("helper bytes", text)
        self.helper.assert_not_called()
        self.report.assert_not_called()
        self.counters.assert_not_called()
        self.pause.assert_called_once_with(3)

    def test_step_report_can_explain_a_jump_with_no_long_sender_gap(self):
        delayed = flight()
        # Move the first completion later so two camera ticks go by
        # between images the sender finishes just one tick apart.
        delayed[1]["elapsed_us"] += 33333
        delayed[2]["wake_us"] = delayed[1]["elapsed_us"]
        text = self.compare(density=True, visual=True, flights=[process(delayed), process(flight())])
        self.assertIn("0 gaps >50 ms", text)
        self.assertIn("ahead 1  behind 0", text)
        self.assertIn("camera 66.67 ms  sender 33.33 ms", text)

    def test_density_guards_misleading_comparisons(self):
        for changes, reason in [({}, "Expected two distinct skies"), ({"resizes": 1}, "Pane changed"),
                                ({"pose_us": 100000}, "Camera positions")]:
            other = flight()
            other[-1].update(changes)
            text = self.compare(density=True, flights=[process(flight()), process(other)])
            self.assertIn(reason, text)
            self.assertNotIn("Whole helper bytes out,", text)
        with self.assertRaisesRegex(ValueError, "unexpected adaptation"):
            self.compare(density=True, visual=True, flights=[process(paced(True))])

    def test_adaptive_pair_checks_spacing_without_assuming_identical_poses(self):
        for reverse in (False, True):
            text = self.compare(reverse=reverse, adaptive=True, flights=[process(paced()), process(paced(True))])
            self.assertIn("15 Mb/s terminal budget", text)
            self.assertIn("Gaps include deliberate pacing", text)
            self.assertIn("1. png8 scale=0.21875 adaptive=" + ("crowd" if reverse else "1"), text)
            self.assertIn("peak fade of optional galaxies 10.0%", text)
            self.assertIn("density changes 0.07s", text)
            self.assertIn("final 10.0% from 0.10s", text)
            self.assertIn("Watch the background", text)
            self.assertIn("rate changes none", text)
            self.assertIn("interval error 0.37 ms", text)
            self.assertIn("23-27s  0 fresh  no interval", text)
            self.assertIn("Pacing can change camera positions", text)
            self.assertEqual(text.count("helper bytes out per fresh image"), 2)
            for wrong in ("matched", "p95 timing error", "Whole helper bytes out,", "late "):
                self.assertNotIn(wrong, text)
            commands = [item.args[0] for item in self.run.call_args_list]
            if reverse:
                commands.reverse()
            control, fade = commands
            self.assertTrue({"format=png8", "scale=0.21875", "place_ms=0", "fps=30", "seed=3", "mbps=15",
                             "adaptive=1", "seconds=30", "--trace"}.issubset(control))
            self.assertEqual(fade, ["adaptive=crowd" if a == "adaptive=1" else a for a in control])
            keys = [v.split("=")[0] for v in control if "=" in v]
            self.assertEqual(len(keys), len(set(keys)))

    def test_visual_adaptive_pair_reports_absent_fade_and_early_exit_without_traffic(self):
        text = self.compare(visual=True, adaptive=True, flights=[process(paced()), process(paced())])
        self.assertIn("did not exercise the density change", text)
        self.helper.assert_not_called()
        self.counters.assert_not_called()
        self.report.assert_not_called()
        self.pause.assert_called_once_with(3)
        dismissed = paced()
        dismissed[-1]["limit_reached"] = 0
        text = self.compare(visual=True, adaptive=True, flights=[process(dismissed)])
        self.assertIn("Stopped before", text)
        self.run.assert_called_once()
        self.pause.assert_not_called()

    def test_budget_pressure_is_distinct_from_a_slow_write(self):
        rows = paced()
        # Exact allowance, then a big interrupted upload, then one byte over.
        for row, size in zip(rows, (0, 62_500, 130_000, 192_501)):
            row["upload_bytes"] = size
        rows[2]["resizes"] = 1
        rows[-1].update(resizes=1, wake_us=105_000, elapsed_us=113_000, write_us=8_300)
        text = self.compare(visual=True, adaptive=True, flights=[process(rows), process(paced(True))])
        self.assertIn("1/2 uploads above 62,500 B per frame  longest write 6.30 ms", text)
        self.assertIn("0/2 uploads above 62,500 B per frame  longest write 1.00 ms", text)

    def test_catch_up_compares_camera_time_with_sender_time_and_skips_resizes(self):
        rows = [dict(ticks=i + 1, elapsed_us=t, pose_us=p, resizes=0, crowd_fade=1000)
                for i, (t, p) in enumerate([(0, 0), (42_649, 33_334), (66_236, 66_667),
                                             (111_236, 101_667), (144_236, 135_667)])]
        # The final delay was larger, but only 1 ms of it was made up.
        self.assertEqual(list(pair.paced_gaps(rows, rows)), [
            "  largest delay then catch-up at 0.043s  sender 42.65/23.59 ms  camera 33.33/33.33 ms  fade 100.0%"
        ])
        for row in rows[1:]:
            row["resizes"] = 1
        self.assertEqual(list(pair.paced_gaps(rows, rows[:3])), [])
        for row in rows:
            row.update(resizes=0, pose_us=row["elapsed_us"])
        self.assertEqual(list(pair.paced_gaps(rows, rows)), [])
        rows[1]["pose_us"] -= 1
        self.assertEqual(list(pair.paced_gaps(rows, rows)), [])

    def test_budget_lower_bound_uses_the_previous_upload_and_subtracts_its_write(self):
        rows = [dict(ticks=i + 1, elapsed_us=t, wake_us=t - cost, pose_us=t, resizes=0,
                     upload_bytes=total) for i, (t, cost, total) in enumerate([
                         (10_000, 1_000, 100_000),  # 53.33 ms cost, 52.33 ms left
                         (70_000, 5_000, 200_000),  # same cost, 48.33 ms left
                         (124_000, 1_000, 300_000),  # interrupted transfer
                         (180_000, 2_000, 397_500),  # 52 ms cost, exactly 50 ms left
                         (234_000, 1_000, 497_500),
                     ])]
        images = [rows[i] for i in (0, 1, 3, 4)]
        self.assertEqual(list(pair.paced_gaps(rows, images)), [
            "  budget alone required >50 ms for at least 1/3 long sender intervals"
        ])

    def test_adaptive_pair_retains_pane_stream_and_budget_guards(self):
        different = paced(True)
        different[-1]["resizes"] = 1
        text = self.compare(adaptive=True, flights=[process(paced()), process(different)])
        self.assertIn("Pane changed", text)
        text = self.compare(adaptive=True, quiet=False, flights=[process(paced()), process(paced(True))])
        self.assertIn("unconfirmed", text)
        early = paced()
        for row in early:
            row["upload_bytes"] = row["skies"] * 200_000
        for rows, reason in [(early, "before budget"), (flight(), "rebuild"), (paced(True), "rate-only")]:
            with self.assertRaisesRegex(ValueError, reason):
                self.compare(visual=True, adaptive=True, flights=[process(rows)])
            self.run.assert_called_once()

    def test_focus_reports_settings_after_the_pair_and_only_changes_the_requested_variables(self):
        other = flight()
        other[-1]["png8_crc32"] = 9
        for choice, scale, palette in [("gradient", 0.25, "gradient"), ("large", 0.25, "standard"),
                                       ("base", 0.21875, "standard")]:
            for reverse in (False, True):
                text = self.compare(focus=choice, visual=True, reverse=reverse,
                                    flights=[process(flight()), process(other)])
                intro, results = text.split("Traffic unmeasured.")
                self.assertNotIn("palette=", intro)
                self.assertNotIn("scale=", intro)
                self.assertIn("2. png8", intro)
                self.assertIn(f"scale={scale}  palette={palette}  crowd=0.5", results)
                self.assertIn("Mean upload at shared poses", results)
                self.assertIn("different PNG8 settings at matching positions", results)
                self.helper.assert_not_called()
                self.counters.assert_not_called()
                self.report.assert_not_called()
                self.pause.assert_called_once_with(3)
                commands = [call.args[0] for call in self.run.call_args_list]
                compact, trial = reversed(commands) if reverse else commands
                self.assertTrue({"format=png8", "scale=0.25", "palette=compact", "crowd=0.5", "fps=30",
                                 "seed=3", "place_ms=0", "adaptive=0", "mbps=0"}.issubset(compact))
                change = {"scale=0.25": f"scale={scale}", "palette=compact": f"palette={palette}"}
                self.assertEqual(trial, [change.get(x, x) for x in compact])

    def test_focus_traffic_requires_distinct_images_and_matching_views(self):
        for change, reason in [({}, "Expected distinct"), ({"resizes": 1}, "Pane changed"),
                               ({"pose_us": 100000}, "Camera positions")]:
            other = flight()
            other[-1].update(change)
            text = self.compare(focus="gradient", flights=[process(flight()), process(other)])
            self.assertIn(reason, text)
            self.assertNotIn("Whole helper bytes out,", text)
        other = flight()
        other[-1]["png8_crc32"] = 1
        for reverse in (False, True):
            text = self.compare(focus="gradient", reverse=reverse, flights=[process(flight()), process(other)],
                                outbound=(2000, 2100))
            self.assertIn("gradient at 0.25 vs compact at 0.25 +5.0% over 2 matched camera positions", text)

    def test_only_one_pair_can_run_at_a_time(self):
        for a, b in [("--adaptive", "--scales"), ("--density", "--scales"), ("--adaptive", "--density"),
                     ("--density", "--focus")]:
            with patch.object(pair.sys, "argv", ["phone_handoff.py", a, b]), \
                    redirect_stderr(StringIO()) as err, self.assertRaises(SystemExit):
                pair.main()
            self.assertIn("not allowed with argument", err.getvalue())

    def test_visual_keeps_timing_and_checksums_without_reading_network_or_server_state(self):
        for reverse in (False, True):
            text = self.compare(reverse=reverse, visual=True)
            self.helper.assert_not_called()
            self.counters.assert_not_called()
            self.report.assert_not_called()
            self.pause.assert_called_once_with(3)
            self.assertIn("Traffic unmeasured", text)
            self.assertEqual(text.count("Sender gaps by end time"), 2)
            self.assertEqual(text.count("p95 timing error"), 2)
            self.assertEqual(text.count("write change 0.00 ms  remaining error 33.33 ms"), 2)
            self.assertIn("PNG8 checksums matched at 2/2", text)
            self.assertNotIn("helper bytes", text)
            self.assertNotIn("shared vs inline", text)
            self.assertEqual(self.run.call_count, 2)
            first = "shm-png8" if reverse else "png8"
            self.assertIn(f"1. {first}", text)
            self.assertIn(f"format={first}", self.run.call_args_list[0].args[0])

    def test_visual_still_checks_the_transfer_and_the_images(self):
        with self.assertRaisesRegex(ValueError, "requested transfer"):
            self.compare(visual=True, flights=[process(flight(True))])
        other = flight(True)
        other[-1]["png8_crc32"] = 12345
        text = self.compare(visual=True, flights=[process(flight()), process(other)])
        self.assertIn("First mismatch", text)

    def test_check_counts_apps_without_a_terminal_or_flight(self):
        output = StringIO()
        with redirect_stdout(output), patch.object(pair.sys, "argv", ["phone_handoff.py", "--check"]), \
                patch.object(pair.sys, "platform", "darwin"), patch.object(meter, "helper", return_value=TARGET), \
                patch.object(meter, "samples") as counters, patch.object(pair.placement, "run_flight") as run:
            pair.main()
            counters.assert_not_called()
            run.assert_not_called()
        self.assertIn("Found 1 app on built-in Tailscale", output.getvalue())
        self.assertIn("Peer route unknown", output.getvalue())
        self.assertNotIn("private", output.getvalue())

    def test_early_dismissal_stops_the_pair_and_preserves_completed_results(self):
        for index in (0, 1):
            rows = [flight(), flight(True)]
            rows[index][-1]["limit_reached"] = 0
            for visual in (False, True):
                text = self.compare(visual=visual, flights=list(map(process, rows)))
                self.assertIn("Stopped before", text)
                self.assertEqual(self.run.call_count, index + 1)
                self.assertEqual(text.count("p95 timing error"), index)
                self.assertEqual(text.count("helper bytes out per fresh"), 0 if visual else index)
                self.assertEqual(self.pause.call_count, index if visual else 0)
                self.report.assert_not_called()

    def test_refusal_of_second_medium_preserves_the_first(self):
        refused = subprocess.CompletedProcess([], 1, stderr="no Kitty shared memory confirmation")
        with self.assertRaisesRegex(ValueError, "no Kitty"):
            self.compare(flights=[process(flight()), refused])
        self.assertIn("helper bytes out per fresh image 1000.5", self.output.getvalue())
        self.report.assert_not_called()

    def test_ambiguous_helper_or_a_replaced_app_never_yields_a_pair(self):
        for clients in ([], ["a", "b"]):
            with self.assertRaisesRegex(ValueError, f"one app on built-in Tailscale.*Found {len(clients)} .*--visual"):
                self.compare(helpers=[replace(TARGET, apps=frozenset(clients))])
            self.run.assert_not_called()
            self.counters.assert_not_called()
        for n in (1, 2):
            with self.assertRaisesRegex(ValueError, "changed"):
                self.compare(helpers=[TARGET] * n + [OTHER])
            self.assertEqual(self.run.call_count, n)
            self.report.assert_not_called()

    def test_unequal_work_and_unknown_streams_get_no_ratio(self):
        for change, reason in [
            ({"resizes": 1}, "Pane changed"),
            ({"width": 900}, "Pane changed"),
            ({"uploads": 3}, "counts differ"),
            ({"png8_crc32": 3}, "images differ"),
            ({"pose_us": 100000}, "images differ"),
        ]:
            other = flight(True)
            other[-1].update(change)
            text = self.compare(flights=[process(flight()), process(other)])
            self.assertIn(reason, text)
            self.assertNotIn("shared vs inline", text)
        text = self.compare(quiet=False)
        self.assertIn("unconfirmed", text)
        self.assertNotIn("shared vs inline", text)

    def test_no_spurious_saving_on_a_silent_helper(self):
        for values in [(0, 0), (1200, 0), (0, 1200)]:
            text = self.compare(outbound=values)
            self.assertIn("No outbound traffic", text)
            self.assertNotIn("shared vs inline", text)

    def test_unpaired_image_disables_ratio_even_if_all_common_checksums_agree(self):
        other = flight(True)
        other[2].update(batches=2, skies=2, uploads=2, pose_us=33333, png8_crc32=3, shared_bytes=1600)
        other[-1].update(batches=3, skies=3, uploads=3, shared_bytes=2400)
        text = self.compare(flights=[process(flight()), process(other)])
        self.assertIn("matched at 2/2", text)
        self.assertIn("Unpaired images 0 / 1", text)
        self.assertNotIn("shared vs inline", text)

    def test_stale_binary_or_wrong_transfer_cannot_confirm_the_handoff(self):
        for update, message in [({"png8_crc32": -1}, "PNG8 checksum"), ({"shared_bytes": 1}, "requested transfer")]:
            rows = flight()
            rows[-1].update(update)
            with self.assertRaisesRegex(ValueError, message):
                self.compare(flights=[process(rows)])
            self.run.assert_called_once()


if __name__ == "__main__":
    unittest.main()
