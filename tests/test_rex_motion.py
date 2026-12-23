"""Check playback order and byte accounting without accessing Rex or a device."""

import base64
from contextlib import nullcontext, redirect_stdout
import gzip
from io import StringIO
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch

import rex_motion as motion
from png8_reader import decode_png, field_palette


class Motion(unittest.TestCase):
    def test_clip_keeps_every_other_pose_and_validates_the_rest(self):
        # The middle value contributes to reconstruction despite not being displayed.
        values = bytes([1, 2, 4, 8] + [0] * 356)
        with tempfile.TemporaryDirectory() as dest, patch.multiple(motion, WIDTH=1, HEIGHT=1):
            path = Path(dest) / "small.bin"
            path.write_bytes(gzip.compress(field_palette() + values))
            frames = list(motion.pictures(path))
            self.assertEqual(len(frames), 90)
            self.assertEqual([decode_png(png, indexed=True)[2] for png in frames[:3]],
                             [b"\1", b"\7", b"\17"])
            for data in (field_palette() + values[:-1], field_palette() + values + b"x", bytes(768) + values):
                path.write_bytes(gzip.compress(data))
                with self.assertRaises(ValueError):
                    list(motion.pictures(path))

    def test_kitty_chunks_and_frame_gap(self):
        png = bytes(range(256)) * 25
        for frame in (0, 1, 2, 3):
            wire = motion.upload(45, png, frame, quiet=0)
            commands = re.findall(rb"\033_G([^;]+);([^\033]+)\033\\", wire)
            self.assertEqual([len(body) for _, body in commands], [4096, 4096, 344])
            self.assertEqual(b"".join(base64.b64decode(b, validate=True) for _, b in commands), png)
            for index, (keys, _) in enumerate(commands):
                self.assertEqual(b"a=f" in keys, bool(frame))
                self.assertEqual(b"i=45" in keys, not index)
                self.assertEqual(b"m=1" in keys, index < 2)
                self.assertIn(b"q=0", keys)
            if frame:
                self.assertIn(f"z={motion.GAPS[frame%3]},".encode(), commands[0][0])
        self.assertEqual(sum(motion.GAPS) * 30, 3000)

    def test_two_loops_swap_images_inside_one_update(self):
        frames = [bytes([idx]) for idx in range(90)]
        live, selects, auto = motion.passes(40, frames, 80, 31)
        self.assertEqual([len(live), len(selects), len(auto)], [180, 180, 1])
        old = None
        for i, (swap, selection) in enumerate(zip(live, selects)):
            img = 41 + i % 2
            payload = motion.upload(img, frames[i % 90])
            self.assertEqual(swap, payload + motion.place(img, 80, 31, old))
            self.assertIn(b"c=80,r=30,", swap)
            self.assertTrue(swap.endswith(b"\033[?2026l"))
            self.assertEqual(selection, motion.command(f"a=a,i=40,c={i%90+1},q=2"))
            old = img
        self.assertEqual(auto, [motion.command("a=a,i=40,s=3,v=3,q=2")])

    def test_acknowledgements_are_checked_before_playback(self):
        base = motion.command("i=40;OK")
        good = motion.command("i=40,r=2;OK")
        for reply in (good, base, motion.command("i=40,r=3;OK"), b"q", good+b"x"):
            with patch.object(motion, "send") as send, patch.object(motion, "wait"), \
                    patch.object(motion.select, "select", return_value=([0], [], [])), \
                    patch.object(motion.os, "read", side_effect=[base[:2], base[2:], reply]):
                if reply == good:
                    motion.preload(40, [b"a", b"b"], None)
                    self.assertEqual(send.call_args.args, (motion.command("a=a,i=40,r=1,z=33,q=2"),))
                else:
                    with self.assertRaises(motion.Stopped):
                        motion.preload(40, [b"a", b"b"], None)

    def test_rolling_buffer_retires_oldest_before_append(self):
        frames = [bytes([i]) for i in range(90)]
        queue = list(range(45))
        script = list(motion.buffered_pass(40, frames))
        self.assertEqual(len(script), 180)
        for tick, data in enumerate(script):
            expected = motion.control(40, "s=2") if not tick else b""
            if tick > 15:
                self.assertEqual(queue.pop(0), tick - 16)
                expected += motion.command("a=d,d=f,i=40,r=1,q=1")
            index = tick + 45
            if index < 180:
                queue.append(index)
                gap = (33, 33, 34)[index % 3]
                expected += motion.command(f"a=f,z={gap},t=d,f=100,i=40,q=1,m=0;",
                                           base64.b64encode(frames[index % 90]))
            self.assertEqual(data, expected)
            self.assertIn(tick, queue)
            self.assertLess(len(queue) * motion.WIDTH * motion.HEIGHT * 4, 40 * 1024**2)
        self.assertEqual(queue, list(range(164, 180)))
        with patch.object(motion, "WIDTH", 1000), patch.object(motion, "pane", return_value=(24, 80)):
            with self.assertRaisesRegex(ValueError, "40 MiB"):
                motion.compare(frames, buffered=True)

    def test_buffered_comparison_uses_identical_stall_schedule(self):
        def wait(deadline, size):
            nonlocal now
            now = max(now, deadline)

        for reverse in (False, True):
            now = 0
            replies = [motion.command("i=100000;OK")]
            replies.extend(motion.command(f"i=100000,r={i};OK") for i in range(2, 46))
            with patch.object(motion, "pane", return_value=(30, 80, 1600, 2160)), \
                    patch.object(motion.secrets, "randbelow", return_value=0), \
                    patch.object(motion.termios, "tcgetattr", return_value="saved"), \
                    patch.object(motion.tty, "setraw"), patch.object(motion.termios, "tcsetattr") as restore, \
                    patch.object(motion.select, "select", return_value=([0], [], [])), \
                    patch.object(motion.os, "read", side_effect=replies), \
                    patch.object(motion.time, "monotonic", side_effect=lambda: now), \
                    patch.object(motion, "wait", side_effect=wait), patch.object(motion, "send") as send:
                _, windows = motion.compare([b"x"] * 90, reverse, buffered=True)
            names = [w.name for w in windows]
            self.assertEqual(names, ["Load", "Buffered PNG", "Live PNG"] if reverse
                             else ["Live PNG", "Load", "Buffered PNG"])
            self.assertEqual(windows[names.index("Load")].count, 45)
            for w in windows:
                if w.name != "Load":
                    self.assertEqual(len(w.times), 180)
                    self.assertAlmostEqual(w.end - w.start, 6)
                    stalls = [i for i, (a, b) in enumerate(zip(w.times, w.times[1:]), 1) if b-a > .1]
                    self.assertEqual(stalls, [30, 60, 90, 120])
                    for i in stalls:
                        self.assertAlmostEqual(w.times[i] - w.start, i / 30 + .2)
            wire = b"".join(call.args[0] for call in send.call_args_list)
            self.assertIn(motion.control(100000, "r=1,z=33"), wire)
            self.assertIn(b"a=f,z=34,t=d,f=100,i=100000,q=0", wire)
            self.assertEqual(wire.count(motion.control(100000, "s=2")), 1)
            self.assertIn(motion.control(100000, "s=1") + motion.delete(100000), wire)
            restore.assert_called_once_with(0, motion.termios.TCSANOW, "saved")

    def test_refill_pair_changes_only_sender_timing(self):
        now = 0
        def wait(deadline, size):
            nonlocal now
            now = max(now, deadline)

        with patch.object(motion, "pane", return_value=(30, 80, 1600, 2160)), \
                patch.object(motion.termios, "tcgetattr"), patch.object(motion.tty, "setraw"), \
                patch.object(motion.termios, "tcsetattr"), patch.object(motion, "send") as send, \
                patch.object(motion, "preload", return_value=123) as preload, \
                patch.object(motion.time, "monotonic", side_effect=lambda: now), \
                patch.object(motion, "wait", side_effect=wait):
            _, windows = motion.compare([b"x"] * 90, refill=True)
        self.assertEqual([w.name for w in windows], ["Load", "Burst refill", "Load", "Paced refill"])
        self.assertEqual(preload.call_count, 2)
        self.assertEqual(preload.call_args_list[0], preload.call_args_list[1])
        burst, paced = windows[1::2]
        writes = [c.args[0] for c in send.call_args_list if b"a=f," in c.args[0] or b"d=f," in c.args[0]]
        self.assertEqual(len(writes), 360)
        self.assertEqual(writes[:180], writes[180:])
        self.assertAlmostEqual(paced.end - paced.start, 6)
        self.assertGreaterEqual(min(b-a for a,b in zip(paced.times, paced.times[1:])), .025 - 1e-9)
        for i in (30, 60, 90, 120):
            self.assertAlmostEqual(burst.times[i+1], burst.times[i])
            self.assertAlmostEqual(paced.times[i] - paced.start, i/30 + .2)
            self.assertAlmostEqual(paced.times[i+24] - paced.start, (i+24)/30)

    def test_clock_marks_every_pose_without_changing_the_rest(self):
        size = motion.WIDTH * motion.HEIGHT
        pixels = bytes([4]) * size
        self.assertEqual(field_palette()[:6], bytes([0] * 3 + [255] * 3))
        marked = {motion.mark_pose(pixels, i) for i in range(90)}
        self.assertEqual(len(marked), 90)
        for frame in marked:
            self.assertEqual(frame[14 * motion.WIDTH:], pixels[14 * motion.WIDTH:])
            for start in range(0, 14 * motion.WIDTH, motion.WIDTH):
                self.assertEqual(frame[start + 18:start + motion.WIDTH],
                                 pixels[start + 18:start + motion.WIDTH])

    def test_clock_static_control_and_paced_refill(self):
        frames = [bytes([i]) for i in range(90)]
        for reverse in (False, True):
            now = 0

            def wait(deadline, size):
                nonlocal now
                now = max(now, deadline)

            with patch.object(motion, "pane", return_value=(30, 80, 1600, 2160)), \
                    patch.object(motion.termios, "tcgetattr"), patch.object(motion.tty, "setraw"), \
                    patch.object(motion.termios, "tcsetattr"), patch.object(motion, "send") as send, \
                    patch.object(motion, "preload", return_value=123) as preload, \
                    patch.object(motion.time, "monotonic", side_effect=lambda: now), \
                    patch.object(motion, "wait", side_effect=wait):
                _, windows = motion.compare(frames, reverse=reverse, clock=True)
            order = [frames, frames[:45]]
            self.assertEqual([c.args[1] for c in preload.call_args_list], order[::-1] if reverse else order)
            by_name = {w.name: w for w in windows}
            for label in ("Preloaded", "Paced refill"):
                self.assertAlmostEqual(by_name[label].end - by_name[label].start, 18)
            self.assertEqual(by_name["Preloaded"].count, 1)
            times = by_name["Paced refill"].times
            self.assertEqual(len(times), 540)
            self.assertEqual(sum(b-a > .1 for a, b in zip(times, times[1:])), 12)
            wire = b"".join(c.args[0] for c in send.call_args_list)
            self.assertEqual(wire.count(b"s=3,v=7,"), 1)
            self.assertEqual(wire.count(b"a=f,"), 540 - 45)
            self.assertEqual(wire.count(b"d=f,"), 540 - 16)

    def paired_trials(self, **options):
        now = 0

        def wait(deadline, size):
            nonlocal now
            now = max(now, deadline)

        with patch.object(motion, "pane", return_value=(30, 80, 1600, 2160)), \
                patch.object(motion.termios, "tcgetattr"), patch.object(motion.tty, "setraw"), \
                patch.object(motion.termios, "tcsetattr"), patch.object(motion, "send") as send, \
                patch.object(motion, "preload", return_value=123) as preload, \
                patch.object(motion.time, "monotonic", side_effect=lambda: now), \
                patch.object(motion, "wait", side_effect=wait):
            _, windows = motion.compare([bytes([n]) for n in range(90)], **options)
        return [w for w in windows if w.name != "Load"], preload.call_args_list, [c.args[0] for c in send.call_args_list]

    def test_phase_keeps_identical_writes_and_absolute_deadlines(self):
        for reverse in (False, True):
            runs, loads, wire = self.paired_trials(phase=True, reverse=reverse)
            self.assertEqual([len(c.args[1]) for c in loads], [45, 45])
            self.assertEqual(runs[0].nbytes, runs[1].nbytes)
            uploads = [b for b in wire if b"a=f," in b]
            self.assertEqual(len(uploads), 630)
            self.assertEqual(uploads[:315], uploads[315:])
            for index, run in enumerate(runs):
                self.assertEqual(len(run.times), 360)
                self.assertEqual(len(run.refills), 315)
                self.assertAlmostEqual(run.end - run.start, 12)
                delay = (index ^ reverse) / 60
                for i, begin, end in run.refills:
                    self.assertAlmostEqual(run.times[i], run.start + i / 30)
                    self.assertAlmostEqual(begin - run.times[i], delay)

    def test_eight_ms_refill(self):
        runs, _, _ = self.paired_trials(phase=True, phase_offset=0.008, reverse=True)
        self.assertEqual([r.name for r in runs], ["8.00 ms refill", "Immediate refill"])
        self.assertEqual(runs[0].nbytes, runs[1].nbytes)
        for run, delay in zip(runs, (0.008, 0)):
            self.assertEqual(len(run.refills), 315)
            for i, begin, _ in run.refills:
                self.assertAlmostEqual(begin - run.times[i], delay)

    def test_slow_refill_does_not_move_future_deadlines(self):
        now = 0

        def wait(deadline, size):
            nonlocal now
            now = max(now, deadline)

        def send(data):
            nonlocal now
            if data == b"slow":
                now += 0.025

        with patch.object(motion, "send", side_effect=send), \
                patch.object(motion.time, "monotonic", side_effect=lambda: now), \
                patch.object(motion, "wait", side_effect=wait):
            script = [(b"s", b""), (b"s", b"slow"), (b"s", b"ok"), (b"s", b"")]
            result = motion.run_phase("Half", script, None, 1 / 60)
        self.assertAlmostEqual(result.times[2], 0.075)
        self.assertAlmostEqual(result.refills[1][1], 2.5 / 30)
        self.assertAlmostEqual(result.times[3], 0.100)
        self.assertIn("1 past next tick", result.describe())

    def test_ring_selects_current_pose_before_replacing_retired_slot(self):
        frames = [bytes([n]) for n in range(90)]
        slots = frames[:45]
        ticks = list(motion.ring_pass(40, frames, 4))
        self.assertEqual(len(ticks), 360)
        for n, data in enumerate(ticks):
            slot = n % 45
            select = motion.control(40, f"c={slot + 1}")
            self.assertTrue(data.startswith(select))
            self.assertEqual(slots[slot], frames[n % 90])
            if 1 <= n <= 315:
                keys, body = data[len(select)+3:-2].split(b";")
                retired = (n - 1) % 45
                self.assertIn(f",r={retired+1},".encode(), keys)
                self.assertIn(b"a=f,", keys)
                self.assertIn(b",q=1,", keys)
                slots[retired] = base64.b64decode(body, validate=True)
            else:
                self.assertEqual(data, select)
        for reverse in (False, True):
            runs, loads, wire = self.paired_trials(ring=True, reverse=reverse)
            self.assertEqual([len(c.args[1]) for c in loads], [45])
            self.assertEqual([w.count for w in runs], [360, 360])
            self.assertEqual(sum(b"a=f," in b for b in wire), 315)
            self.assertFalse(any(b"s=3," in b for b in wire))

    def test_selection_reuses_frames_at_live_cadence(self):
        for reverse in (False, True):
            runs, loads, wire = self.paired_trials(selection=True, reverse=reverse)
            self.assertEqual(len(loads), 1)
            self.assertEqual(len(loads[0].args[1]), 90)
            self.assertEqual([w.name for w in runs], list(motion.MODES[:2])[::-1 if reverse else 1])
            self.assertEqual(sum(b"a=T," in b or b"a=t," in b for b in wire), 360)
            selected = [int(n) for b in wire for n in re.findall(rb",c=(\d+),q=2", b)]
            self.assertEqual(selected, [1] + list(range(1, 91)) * 4)
            self.assertEqual([w.count for w in runs], [360, 360])
            self.assertAlmostEqual(runs[0].end - runs[0].start, 12)
            self.assertFalse(any(b"s=3," in b for b in wire))

    def test_rolling_changes_only_viewer_delay(self):
        for reverse in (False, True):
            runs, loads, wire = self.paired_trials(rolling_pair=True, reverse=reverse)
            expected = [(33, 33, 34), (25, 25, 25)]
            if reverse:
                expected.reverse()
            self.assertEqual([c.args[3] for c in loads], expected)
            self.assertEqual([len(c.args[1]) for c in loads], [45, 45])
            ticks = [b for b in wire if b"a=f," in b or b"d=f," in b]
            self.assertEqual(len(ticks), 1080)
            for i, run in enumerate(runs):
                self.assertAlmostEqual(run.end - run.start, 18)
                self.assertEqual(sum(b - a > .2 for a, b in zip(run.times, run.times[1:])), 12)
                data = b"".join(ticks[i*540:(i+1)*540])
                self.assertEqual(data.count(b"d=f,"), 524)
                self.assertEqual(tuple(map(int, re.findall(rb"a=f,z=(\d+),", data))), expected[i]*165)
            for a, b in zip(runs[0].times, runs[1].times):
                self.assertAlmostEqual(a - runs[0].start, b - runs[1].start)
            normalized = [re.sub(rb"a=f,z=\d+,", b"a=f,", b) for b in ticks]
            self.assertEqual(normalized[:540], normalized[540:])

    def test_sweep_changes_only_preloaded_delays(self):
        for reverse in (False, True):
            runs, loads, wire = self.paired_trials(sweep=True, reverse=reverse)
            self.assertEqual(len(runs), 7)
            self.assertEqual([c.args[1] for c in loads], [[bytes([i]) for i in range(45)]] * 7)
            sums = [50, 75, 96, 100, 102, 125, 150]
            self.assertEqual([sum(c.args[3]) for c in loads], sums[::-1] if reverse else sums)
            self.assertEqual(b"".join(wire).count(b"s=3,v=16,"), 7)
            for w in runs:
                self.assertEqual(w.count, 1)
                self.assertAlmostEqual(w.end - w.start, 6)

    def test_deletion_only_changes_retirement_commands(self):
        frames = [bytes([n]) for n in range(90)]
        keep = list(motion.buffered_pass(40, frames, 1, retire_old=False))
        delete = list(motion.buffered_pass(40, frames, 1))
        retire = motion.command("a=d,d=f,i=40,r=1,q=1")
        self.assertEqual(len(keep), 45)
        self.assertEqual(delete[:16], keep[:16])
        self.assertEqual(delete[16:45], [retire + data for data in keep[16:]])
        self.assertEqual(delete[45:], [retire] * 45)
        for reverse in (False, True):
            runs, loads, wire = self.paired_trials(deletion=True, reverse=reverse)
            names = ["Delete", "Keep"] if reverse else ["Keep", "Delete"]
            self.assertEqual([w.name for w in runs], names + names[::-1])
            self.assertEqual([c.args[1] for c in loads], [frames[:45]] * 4)
            self.assertEqual(b"".join(wire).count(b"s=2,"), 4)
            for w in runs:
                self.assertAlmostEqual(w.end - w.start, 4.5)
                for i, at in enumerate(w.times):
                    self.assertAlmostEqual(at - w.start, i / 30)

    def test_cadence_resamples_source_and_requests_three_seconds(self):
        with tempfile.TemporaryDirectory() as dest, patch.multiple(motion, WIDTH=1, HEIGHT=1):
            path = Path(dest) / "clip.bin"
            path.write_bytes(gzip.compress(field_palette() + bytes(n ^ max(0, n-1) for n in range(180))
                                           + bytes(180)))
            frames = list(motion.pictures(path, fps=24))
            indices = [decode_png(p, indexed=True)[2][0] for p in frames]
            self.assertEqual(indices, [(5*i + 1)//2 for i in range(72)])
        runs, loads, wire = self.paired_trials(frames24=frames)
        self.assertEqual([len(c.args[1]) for c in loads], [90, 72])
        for c in loads:
            self.assertEqual(sum(c.args[3][i % 3] for i in range(len(c.args[1]))), 3000)
        self.assertEqual([w.count for w in runs], [1, 1])
        self.assertEqual(b"".join(wire).count(b"s=3,v=7,"), 2)
        self.assertNotIn(b"d=f,", b"".join(wire))

    def test_traffic_edges_do_not_enter_playback(self):
        samples = [(i, 0, n) for i, n in enumerate([0, 100, 150, 270, 300, 305, 310, 500])]
        windows = [motion.Window("Load", 0.7, 2.6, 90, 10, []),
                   motion.Window("Rex clock", 3.2, 6.8, 1, 10, [])]
        _, total, load, play = motion.traffic(samples, windows)
        self.assertIn("bytes_out=500 ", total)
        self.assertIn("bytes_out=270 ", load)
        self.assertIn("bytes_out=10 ", play)
        with self.assertRaises(ValueError):
            list(motion.traffic(samples[:4] + samples[5:], windows))

    def test_two_apps_can_observe_but_replacement_invalidates_the_total(self):
        def helper(other):
            return motion.meter.Helper("server", 42, "today", frozenset({"first", other}))

        for other in ("second", "replacement"):
            window = motion.Window("Rex clock", 0.4, 6.4, 1, 29, [])
            samples = iter((i, 0, 100*i) for i in range(9))
            with patch.object(motion.sys, "argv", ["rex_motion.py", "clip.bin", "--observe"]), \
                    patch.object(motion.sys, "platform", "darwin"), \
                    patch.object(motion.sys.stdin, "isatty", return_value=True), \
                    redirect_stdout(StringIO()) as output, patch.object(output, "isatty", return_value=True), \
                    patch.object(motion.os.path, "samestat", return_value=True), \
                    patch.object(motion, "pictures", return_value=[]), \
                    patch.object(motion, "compare", return_value=((54, 80, 1600, 2160), [window])), \
                    patch.object(motion.meter, "helper", side_effect=[helper("second"), helper(other)]), \
                    patch.object(motion.meter, "samples", return_value=nullcontext(samples.__next__)), \
                    patch.object(motion.meter, "stream_report", return_value=("status", True)):
                if other == "second":
                    motion.main()
                    self.assertIn("connections at both checks = 2", output.getvalue())
                    self.assertIn("Whole Mac Rex Tailscale helper", output.getvalue())
                    self.assertNotIn("first", output.getvalue())
                else:
                    with self.assertRaisesRegex(ValueError, "discard traffic"):
                        motion.main()
                    self.assertNotIn("bytes_out", output.getvalue())

    def test_wait_uses_bounded_polls_and_checks_input_even_after_deadline(self):
        with patch.object(motion, "pane", return_value=(1, 2)), \
                patch.object(motion.select, "poll") as events, \
                patch.object(motion.time, "monotonic", side_effect=[0.0, .0625, .064]), \
                patch.object(motion.os, "read", return_value=b"q"):
            waiter = events.return_value
            waiter.poll.side_effect = [[], [], [(0, motion.select.POLLIN)]]
            with self.assertRaisesRegex(motion.Stopped, "input received"):
                motion.wait(.063, (1, 2))
            self.assertEqual([c.args[0] for c in waiter.poll.call_args_list], [50, 1, 0])

    def test_key_or_resize_restores_terminal_and_deletes_only_own_ids(self):
        for reason in ("input received", "pane changed"):
            with patch.object(motion, "pane", return_value=(30, 80, 1600, 2160)), \
                    patch.object(motion.secrets, "randbelow", return_value=0), \
                    patch.object(motion.termios, "tcgetattr", return_value="saved"), \
                    patch.object(motion.tty, "setraw"), patch.object(motion.termios, "tcsetattr") as restore, \
                    patch.object(motion, "send") as send, \
                    patch.object(motion, "wait", side_effect=motion.Stopped(reason)):
                with self.assertRaisesRegex(motion.Stopped, reason):
                    motion.compare([b"x"] * 90)
                restore.assert_called_once_with(0, motion.termios.TCSANOW, "saved")
                cleanup = send.call_args.args[0]
                self.assertEqual(re.findall(rb"d=I,i=(\d+)", cleanup), [b"100000", b"100001", b"100002"])
                self.assertTrue(cleanup.endswith(b"\033[?25h\033[?1049l"))


if __name__ == "__main__":
    unittest.main()
