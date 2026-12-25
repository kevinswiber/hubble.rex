"""Play the Rex server against the release binary's plugin mode.

The control channel is a pair of pipes and each terminal is a connection to a Unix socket, as in
Rex. A small program stands in for Hubble, except in the last test. For macOS and Linux.
"""
import base64
import contextlib
import json
import os
from pathlib import Path
import queue
import re
import signal
import socket
import struct
import subprocess
import tempfile
import threading
import time
import unittest

ROOT = Path(__file__).resolve().parents[1]
EXE = ROOT / "rust/target/release/hubble-hd"
CHILD = ROOT / "tests/rex_plugin_child.py"
SIZE = {"columns": 80, "rows": 24, "cell_width": 8, "cell_height": 16}
WAIT = 5
STARTUP = 0.55  # A new course waits until the last one is half a second old.
INPUT, RESIZE, WATCHED, CONTEXT, BOUND = 1, 2, 3, 4, 5


def alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


def until(check, what, limit=WAIT):
    end = time.monotonic() + limit
    while not (value := check()):
        if time.monotonic() > end:
            raise AssertionError(f"timed out waiting for {what}")
        time.sleep(0.01)
    return value


class Terminal:
    """The server's end of one terminal stream."""

    def __init__(self, sock, stuck=False):
        self.sock = sock
        self.received = bytearray(sock.recv(17, socket.MSG_WAITALL))
        self.ended = False
        self.reports = 0
        self.reader = threading.Thread(target=self._read, daemon=True)
        if not stuck:
            self.reader.start()

    def _read(self):
        while True:
            try:
                data = self.sock.recv(65536)
            except OSError:
                data = b""
            if not data:
                self.ended = True
                return
            self.received.extend(data)

    @property
    def output(self):
        return bytes(self.received[17:])

    def answer(self, delay):
        """Answer each graphics question and the one after it, as a slow terminal does."""
        def run():
            asked = 0
            while not self.ended:
                output = self.output
                end = output.find(b"\x1b[c", asked)
                if end < 0:
                    time.sleep(0.002)
                    continue
                numbers = re.findall(rb"\x1b_G(?:[^;\x1b]*,)?i=(\d+),[^;\x1b]*a=q", output[asked:end])
                asked = end + 3
                time.sleep(delay)
                with contextlib.suppress(OSError):
                    for number in numbers:
                        self.frame(INPUT, b"\x1b_Gi=" + number + b";OK\x1b\\")
                    self.frame(INPUT, b"\x1b[?62;4c")
        threading.Thread(target=run, daemon=True).start()

    def frame(self, kind, payload=b""):
        self.sock.sendall(struct.pack(">BI", kind, len(payload)) + payload)

    def press(self, keys, action=None):
        """Send a key the way Rex does, with the client first and any bound action next."""
        self.frame(CONTEXT, b'\x01{"client_id":"client:1"}')
        if action:
            self.announce(action)
        self.frame(INPUT, keys)

    def announce(self, action):
        self.frame(BOUND, json.dumps({"actions": [{"method": action, "default": True}]}).encode())

    def report(self, event):
        """The program's next report of this kind. Others before it are skipped."""
        def look():
            lines = re.findall(rb'\{"event".*?\}\n', self.output)
            while self.reports < len(lines):
                found = json.loads(lines[self.reports])
                self.reports += 1
                if found["event"] == event:
                    return found
        return until(look, f"the program's {event} report")

    def hang_up(self):
        with contextlib.suppress(OSError):
            self.sock.shutdown(socket.SHUT_RDWR)

    def close(self):
        self.hang_up()
        if self.reader.ident:
            self.reader.join()
        self.sock.close()


class Rex:
    """Start the plugin and speak the server's side of the control pipes."""

    def __init__(self, folder, program=CHILD, revision=71):
        self.folder = Path(folder)
        self.listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.listener.bind(str(self.folder / "d.sock"))
        self.listener.listen()
        self.listener.settimeout(WAIT)
        self.scratch = self.folder / "scratch"
        self.scratch.mkdir()
        read, self.control = os.pipe()
        self.answers, write = os.pipe()
        self.log = (self.folder / "log").open("w+")
        self.process = subprocess.Popen(
            [EXE, "rex-plugin", *(["--program", program] if program else [])],
            env=dict(os.environ, REX_PLUGIN_PIPES=f"{read},{write}"), cwd=folder,
            pass_fds=(read, write), stdin=subprocess.DEVNULL, stdout=self.log, stderr=self.log)
        os.close(read)
        os.close(write)
        self.messages = queue.Queue()
        self.held = []
        self.terminals = []
        self.ids = self.streams = 0
        threading.Thread(target=self._read, daemon=True).start()
        self.send({"type": "hello", "api_revision": revision, "rex_version": "test", "name": "hubble",
                   "state_dir": str(self.folder), "scratch_dir": str(self.scratch), "settings": {},
                   "data_endpoint": str(self.folder / "d.sock")})
        self.welcome = self.receive(lambda m: m["type"] == "welcome")

    def _read(self):
        with os.fdopen(self.answers, "rb") as pipe:
            for line in pipe:
                self.messages.put(json.loads(line))
        self.messages.put(None)

    def send(self, message):
        os.write(self.control, json.dumps(message).encode() + b"\n")

    def receive(self, wanted, limit=WAIT):
        """The next message that fits. Keep the others for later."""
        for message in self.held:
            if wanted(message):
                self.held.remove(message)
                return message
        end = time.monotonic() + limit
        while True:
            message = self.messages.get(timeout=max(0, end - time.monotonic()))
            if message is None:
                raise AssertionError("the plugin closed its pipe")
            if wanted(message):
                return message
            self.held.append(message)

    def quiet(self, kind, seconds=0.3):
        """Fail if a message of this type arrives."""
        with contextlib.suppress(queue.Empty):
            raise AssertionError(self.receive(lambda m: m["type"] == kind, seconds))

    def request(self, kind, **fields):
        self.ids += 1
        self.send({"type": kind, "id": self.ids, "timeout_ms": 5000, **fields})
        return self.ids

    def reply(self, number, limit=WAIT):
        return self.receive(lambda m: m["type"] == "reply" and m["id"] == number, limit)

    def ask(self, kind, **fields):
        return self.reply(self.request(kind, **fields))

    def create(self, block="block:1", kind="block.create", **fields):
        return self.ask(kind, block_id=block, session_id="session:1", creator="dev.swiber.hubble",
                        flavor="field", caller={}, **fields)

    def open(self, block="block:1", mode=None, stuck=False):
        """Open a block's terminal and take its connection."""
        self.streams += 1
        token = os.urandom(16)
        env = ["TERM=xterm-256color", "COLORTERM=truecolor"] + ([f"HUBBLE_TEST={mode}"] if mode else [])
        answer = self.ask("terminal.open", block_id=block, stream_id=self.streams, size=SIZE, env=env,
                          token=base64.urlsafe_b64encode(token).rstrip(b"=").decode())
        assert "error" not in answer, answer
        terminal = Terminal(self.listener.accept()[0], stuck)
        self.terminals.append(terminal)
        assert terminal.received == b"\x01" + token if stuck else terminal.received[:17] == b"\x01" + token
        return terminal

    def closed(self, limit=WAIT):
        return self.receive(lambda m: m["type"] == "data.closed", limit)

    def children(self):
        found = subprocess.run(["pgrep", "-P", str(self.process.pid)], capture_output=True, text=True)
        return [int(pid) for pid in found.stdout.split()]

    def pauses(self):
        return list(self.scratch.glob("*.pause"))

    def stop(self):
        with contextlib.suppress(OSError):
            os.close(self.control)
        try:
            self.process.wait(timeout=WAIT)
        finally:
            if self.process.poll() is None:
                self.process.kill()
                self.process.wait()
            for terminal in self.terminals:
                terminal.close()
            self.listener.close()
            self.log.close()


class RexPlugin(unittest.TestCase):
    def rex(self, **options):
        # macOS allows 103 bytes in a socket's path, so the folder's name stays short.
        folder = tempfile.TemporaryDirectory(prefix="hb")
        self.addCleanup(folder.cleanup)
        rex = Rex(folder.name, **options)
        self.addCleanup(rex.stop)
        return rex

    def running(self, mode=None, **options):
        """A block with its program up, and what the program said about itself."""
        rex = self.rex()
        self.assertNotIn("error", rex.create(**options))
        terminal = rex.open(mode=mode)
        return rex, terminal, terminal.report("start")

    def gone(self, pid):
        until(lambda: not alive(pid), f"process {pid} to end")

    def test_only_rex_starts_it(self):
        env = {k: v for k, v in os.environ.items() if k != "REX_PLUGIN_PIPES"}
        for args, pipes, message in [
            ([], None, "Rex starts"), (["--nonsense"], None, "usage:"), ([], "3", "two pipes"),
            ([], "0,1", "two pipes"), ([], "200,201", "REX_PLUGIN_PIPES=200,201"),
        ]:
            with self.subTest(args=args, pipes=pipes):
                result = subprocess.run([EXE, "rex-plugin", *args], capture_output=True, text=True, timeout=WAIT,
                                        env=dict(env, REX_PLUGIN_PIPES=pipes) if pipes else env)
                self.assertEqual(result.returncode, 2)
                self.assertIn(message, result.stderr)
        # The word means this only in first place.
        result = subprocess.run([EXE, "scene=field", "rex-plugin"], capture_output=True, text=True, env=env)
        self.assertIn('invalid option "rex-plugin"', result.stderr)

    def test_handshake_and_keepalive(self):
        for server, chosen in [(71, 71), (70, 70), (90, 71)]:
            rex = self.rex(revision=server)
            self.assertEqual(rex.welcome["api_revision"], chosen)
        [creator] = rex.welcome["creators"]
        self.assertEqual((creator["name"], creator["data_streams"]), ("dev.swiber.hubble", True))
        [flavor] = creator["flavors"]
        self.assertEqual((flavor["name"], flavor["ui"], flavor["bound_actions"]), ("field", ["terminal"], True))
        self.assertEqual(rex.ask("ping"), {"type": "reply", "id": rex.ids})
        rex.send({"type": "block.event", "block_id": "block:1", "seq": 7, "event": {"type": "session_attached"}})
        self.assertEqual(rex.receive(lambda m: m["type"] == "ack"), {"type": "ack", "block_id": "block:1", "seq": 7})
        self.assertEqual(rex.ask("something.new")["error"]["code"], "unsupported")
        # None of these wants an answer, and none of them stops the plugin.
        os.write(rex.control, b"not json\n")
        rex.send({"type": "stopping"})
        rex.send({"type": "reply", "id": 5})
        rex.send({"type": "data.cancel", "block_id": "block:1", "stream_id": 3})
        self.assertEqual(rex.ask("ping")["id"], rex.ids)
        self.assertEqual(rex.held, [])

    def test_options_are_checked_before_anything_starts(self):
        rex = self.rex()
        refused = rex.create(options={"fps": 61})
        self.assertEqual(refused["error"]["message"], 'invalid option "fps=61" (see --help)')
        for options in ({"scene": "field"}, {"warp": 1}, {"seed": True}, [1], "seed=1", 7):
            self.assertIn("error", rex.create(options=options), options)
        self.assertEqual(rex.ask("block.create", block_id="block:1", creator="dev.swiber.hubble",
                                 flavor="stars")["error"]["code"], "not_found")
        # A refused block does not exist.
        for kind, fields in [("terminal.open", {"token": ""}), ("block.call", {"method": "pause"})]:
            self.assertEqual(rex.ask(kind, block_id="block:1", **fields)["error"]["code"], "not_found")

    def test_empty_options_mean_no_settings(self):
        rex = self.rex()
        # Rex can encode Lua's empty table as a list.
        empty = [{}, {"options": None}, {"options": {}}, {"options": []}]
        for kind in ("block.create", "block.restore"):
            for number, options in enumerate(empty):
                with self.subTest(kind=kind, options=options):
                    block = f"{kind}:{number}"
                    self.assertNotIn("error", rex.create(block, kind=kind, **options))
                    self.assertEqual(rex.open(block).report("start")["args"], ["scene=field"])

    def test_the_program_starts_with_the_terminal(self):
        rex = self.rex()
        self.assertEqual(rex.create(options={"seed": 101.0, "fps": 60, "only": "pair"}),
                         {"type": "reply", "id": rex.ids})
        self.assertEqual(rex.ask("block.snapshot", block_id="block:1", dir=str(rex.folder))["id"], rex.ids)
        time.sleep(0.2)
        self.assertEqual(rex.children(), [])
        start = rex.open().report("start")
        self.assertEqual(start["args"], ["scene=field", "fps=60", "only=pair", "seed=101"])
        self.assertEqual(start["size"], [80, 24, 640, 384])
        self.assertEqual(start["inherited"], [])
        self.assertTrue(start["leader"] and start["foreground"])
        env = start["env"]
        self.assertEqual((env["TERM"], env["COLORTERM"]), ("xterm-256color", "truecolor"))
        self.assertIsNone(env["REX_PLUGIN_PIPES"])
        self.assertEqual(Path(env["SCREENSAVER_PAUSE_FILE"]).parent, rex.scratch)
        # No word on viewers yet, which means that someone may be watching.
        self.assertEqual(rex.pauses(), [])

    def test_blocks_share_nothing(self):
        rex = self.rex()
        starts = []
        for number in range(4):
            rex.create(f"block:{number}", options={"seed": number + 1})
            starts.append(rex.open(f"block:{number}").report("start"))
        self.assertEqual([s["args"][-1] for s in starts], [f"seed={n}" for n in range(1, 5)])
        self.assertEqual([s["inherited"] for s in starts], [[]] * 4)
        self.assertEqual(len({s["env"]["SCREENSAVER_PAUSE_FILE"] for s in starts}), 4)
        rex.ask("block.close", block_id="block:2")
        self.assertEqual([alive(s["pid"]) for s in starts], [True, True, False, True])

    def test_input_and_resize_reach_the_program(self):
        _, terminal, _ = self.running()
        terminal.press("aß\x1b[A".encode())
        self.assertEqual(terminal.report("input")["keys"].encode("latin1"), "aß\x1b[A".encode())
        # One frame in two writes.
        wire = struct.pack(">BI", INPUT, 5) + b"split"
        terminal.sock.sendall(wire[:7])
        time.sleep(0.05)
        terminal.sock.sendall(wire[7:])
        self.assertEqual(terminal.report("input")["keys"], "split")
        terminal.frame(RESIZE, struct.pack(">4I", 100, 30, 9, 18))
        self.assertEqual(terminal.report("size")["size"], [100, 30, 900, 540])

    def test_nobody_watching_holds_the_program(self):
        rex, terminal, start = self.running()
        pause = Path(start["env"]["SCREENSAVER_PAUSE_FILE"])
        terminal.frame(WATCHED, b"\0")
        until(pause.exists, "the pause file")
        self.assertEqual(pause.stat().st_size, 0)
        first = pause.stat().st_mtime
        # Hubble's lease is 8 seconds.
        until(lambda: pause.stat().st_mtime > first + 1, "a fresh pause file", 3)
        terminal.frame(WATCHED, b"\1")
        until(lambda: not pause.exists(), "the pause file to go")
        # Someone's own hold outlasts a viewer who leaves and comes back.
        self.assertEqual(rex.ask("block.call", block_id="block:1", method="pause", args={})["result"], {"paused": True})
        until(pause.exists, "the pause file")
        terminal.frame(WATCHED, b"\0")
        terminal.frame(WATCHED, b"\1")
        time.sleep(0.2)
        self.assertTrue(pause.exists())
        self.assertEqual(rex.ask("block.call", block_id="block:1", method="pause", args={})["result"], {"paused": False})
        until(lambda: not pause.exists(), "the pause file to go")
        self.assertEqual(rex.ask("block.call", block_id="block:1", method="warp")["error"]["code"], "not_found")

    def test_a_bound_key_acts_and_stays_out_of_the_program(self):
        rex, terminal, start = self.running(options={"seed": 101})
        pause = Path(start["env"]["SCREENSAVER_PAUSE_FILE"])
        terminal.press(b"p", action="pause")
        until(pause.exists, "the pause file")
        terminal.press(b"p", action="pause")
        until(lambda: not pause.exists(), "the pause file to go")
        # Only the key right after the notice is the bound one.
        terminal.press(b"p")
        self.assertEqual(terminal.report("input")["keys"], "p")
        self.assertEqual(terminal.output.count(b'"event": "input"'), 1)
        for _ in range(2):
            old = start["pid"]
            time.sleep(STARTUP)
            terminal.press(b"n", action="new_course")
            start = terminal.report("start")
            self.assertEqual(start["args"], ["scene=field", "seed=101", "seed=0"])
            self.assertFalse(alive(old))
        time.sleep(STARTUP)
        self.assertEqual(rex.ask("block.call", block_id="block:1", method="new_course")["result"], {"started": True})
        self.assertFalse(alive(start["pid"]))
        terminal.report("start")
        # What the old program says as it ends comes before the new one's first word.
        events = re.findall(rb'"event": "(\w+)"', terminal.output)
        self.assertEqual(events, [b"start", b"input"] + [b"stopped", b"start"] * 3)
        rex.quiet("data.closed")
        self.assertFalse(terminal.ended)

    def test_a_terminal_report_does_not_use_up_a_bound_key(self):
        rex, terminal, start = self.running()
        terminal.announce("pause")
        terminal.frame(INPUT, b"\x1b[?997;1n")
        self.assertEqual(terminal.report("input")["keys"], "\x1b[?997;1n")
        terminal.frame(INPUT, b"p")
        terminal.frame(INPUT, b"later")
        self.assertEqual(terminal.report("input")["keys"], "later")
        self.assertTrue(rex.pauses())

    def test_a_course_that_just_started_is_new_enough(self):
        rex, terminal, start = self.running(options={"seed": 101})
        call = {"block_id": "block:1", "method": "new_course"}
        self.assertEqual(rex.ask("block.call", **call)["result"], {"started": True})
        self.assertEqual(rex.children(), [start["pid"]])
        time.sleep(STARTUP)
        first = rex.request("block.call", **call)
        time.sleep(0.02)
        second = rex.request("block.call", **call)
        for number in (first, second):
            self.assertEqual(rex.reply(number)["result"], {"started": True})
        start = terminal.report("start")
        time.sleep(0.3)
        self.assertEqual(rex.children(), [start["pid"]])
        self.assertEqual(terminal.output.count(b'"event": "start"'), 2)
        self.assertNotIn(b"Press any key", terminal.output)

    def test_an_impatient_new_course_keeps_hubble_flying(self):
        rex = self.rex(program=None)
        rex.create(options={"format": "png8", "fps": 30, "seed": 3, "scale": 0.125})
        terminal = rex.open()
        # Hubble asks about graphics as it starts. An answer to the last
        # Hubble would mean nothing to the next one.
        terminal.answer(0.05)
        frame = b"\x1b[?2026l"
        until(lambda: frame in terminal.output, "a frame")
        for _ in range(3):
            time.sleep(STARTUP)
            before = len(terminal.output)
            for _ in range(2):
                terminal.press(b"n", action="new_course")
                time.sleep(0.02)
            until(lambda: frame in terminal.output[before:].partition(b"\x1b[?1049h")[2], "a frame of the new flight")
            self.assertEqual(len(rex.children()), 1)
        self.assertNotIn(b"Press any key", terminal.output)
        rex.quiet("data.closed")

    def test_a_clean_exit_closes_the_block(self):
        rex, terminal, start = self.running(mode="flood")
        terminal.press(b"x")
        closed = rex.closed()
        until(lambda: terminal.ended, "the stream to end")
        self.assertEqual(closed, {"type": "data.closed", "block_id": "block:1", "stream_id": 1,
                                  "count": len(terminal.output), "terminal_result": "done"})
        self.assertGreater(closed["count"], 3_000_000)
        self.assertIn(b'"event": "bye"', terminal.output)
        self.assertFalse(alive(start["pid"]))
        self.assertEqual(rex.ask("block.close", block_id="block:1")["id"], rex.ids)

    def test_a_failure_stays_on_screen_until_a_key(self):
        rex, terminal, start = self.running()
        terminal.press(b"q")
        until(lambda: b"status 3" in terminal.output, "the last line")
        self.assertRegex(terminal.output, rb"(?s)no luck\r\n.*Press any key to close")
        self.assertFalse(alive(start["pid"]))
        # The terminal's own reports arrive as input too.
        terminal.frame(INPUT, b"\x1b[?997;1n")
        rex.quiet("data.closed")
        terminal.press(b"p", action="pause")
        self.assertEqual(rex.closed()["count"], len(terminal.output))
        until(lambda: terminal.ended, "the stream to end")
        self.assertEqual(rex.pauses(), [])

    def test_a_killed_program_leaves_a_usable_screen(self):
        rex, terminal, start = self.running()
        os.kill(start["pid"], signal.SIGKILL)
        until(lambda: b"signal 9" in terminal.output, "the last line")
        end = terminal.output.rindex(b"\x1b\\")
        for mode in (2026, 1049, 1000, 1002, 1003, 1006, 1015):
            # Hubble can leave any of these on, and a moving mouse is no key.
            self.assertIn(b"\x1b[?%dl" % mode, terminal.output[end:])
        self.assertEqual(rex.ask("block.call", block_id="block:1", method="new_course")["result"], {"started": True})
        terminal.report("start")

    def test_a_missing_program_says_so(self):
        rex = self.rex(program="/nonexistent/hubble")
        rex.create()
        terminal = rex.open()
        until(lambda: b"Press any key" in terminal.output, "the last line")
        self.assertIn(b"/nonexistent/hubble", terminal.output)
        terminal.press(b" ")
        self.assertEqual(rex.closed()["count"], len(terminal.output))

    def test_a_dead_endpoint_refuses_the_terminal(self):
        rex = self.rex()
        rex.create()
        rex.listener.close()
        answer = rex.ask("terminal.open", block_id="block:1", stream_id=1, size=SIZE, env=[],
                         token=base64.urlsafe_b64encode(os.urandom(16)).rstrip(b"=").decode())
        self.assertIn("stream", answer["error"]["message"])
        time.sleep(0.2)
        self.assertEqual(rex.children(), [])
        self.assertEqual(rex.held, [])

    def test_a_viewer_who_comes_back_gets_one_program(self):
        rex, terminal, start = self.running()
        terminal.frame(WATCHED, b"\0")
        until(rex.pauses, "the pause file")
        terminal.hang_up()
        self.gone(start["pid"])
        until(lambda: not rex.pauses(), "the pause file to go")
        rex.quiet("data.closed")
        second = rex.open().report("start")
        # Even if the old stream has not ended.
        third = rex.open().report("start")
        self.assertFalse(alive(second["pid"]))
        self.assertTrue(alive(third["pid"]))
        self.assertEqual(rex.pauses(), [])

    def test_close_and_shutdown_leave_nothing(self):
        for mode in (None, "stubborn"):
            with self.subTest(mode=mode):
                rex, terminal, start = self.running(mode=mode)
                terminal.frame(WATCHED, b"\0")
                until(rex.pauses, "the pause file")
                rex.create("block:2")
                second = rex.open("block:2", mode).report("start")
                closing = rex.request("block.close", block_id="block:1")
                # The server gives up on a plugin that is late with this.
                began = time.monotonic()
                rex.ask("ping")
                self.assertLess(time.monotonic() - began, 0.5)
                rex.reply(closing)
                self.assertFalse(alive(start["pid"]))
                self.assertEqual(rex.pauses(), [])
                began = time.monotonic()
                rex.send({"type": "shutdown", "grace_ms": 1000})
                bye = rex.receive(lambda m: m["type"] == "bye")
                self.assertLess(time.monotonic() - began, 1)
                self.assertEqual(bye, {"type": "bye", "reason": "shutdown"})
                self.assertFalse(alive(second["pid"]))
                self.assertEqual(rex.process.wait(timeout=WAIT), 0)
                self.assertEqual(rex.held, [])

    def test_close_is_prompt_behind_a_stuck_new_course(self):
        rex = self.rex()
        rex.create()
        # Nothing here cooperates: the program ignores SIGTERM, and the server
        # has stopped reading what it writes.
        rex.open(mode="stubborn,flood", stuck=True)
        time.sleep(STARTUP)
        course = rex.request("block.call", block_id="block:1", method="new_course")
        time.sleep(0.02)
        began = time.monotonic()
        rex.reply(rex.request("block.close", block_id="block:1"), 10)
        took = time.monotonic() - began
        # The server waits 3 seconds.
        self.assertLess(took, 2.7)
        rex.reply(course)
        self.assertEqual(rex.children(), [])

    def test_the_end_of_the_plugin_ends_the_program(self):
        def hang_up(rex):
            os.close(rex.control)
            rex.control = -1

        ends = {"pipe": hang_up}
        # Nobody can clean up after SIGKILL. The kernel hangs up on the program,
        # and the pause file goes stale.
        for name in ("SIGTERM", "SIGHUP", "SIGINT", "SIGKILL"):
            ends[name] = lambda rex, name=name: rex.process.send_signal(getattr(signal, name))
        for name, end in ends.items():
            with self.subTest(end=name):
                rex, terminal, start = self.running()
                terminal.frame(WATCHED, b"\0")
                until(rex.pauses, "the pause file")
                end(rex)
                status = rex.process.wait(timeout=WAIT)
                self.assertEqual(status, 0 if name == "pipe" else -getattr(signal, name))
                self.gone(start["pid"])
                self.assertEqual(len(rex.pauses()), int(name == "SIGKILL"))

    def test_a_slow_server_holds_up_only_that_block(self):
        rex = self.rex()
        rex.create("block:1")
        rex.create("block:2")
        # Its program cannot get its first words out.
        rex.open("block:1", "flood", stuck=True)
        time.sleep(0.3)
        other = rex.open("block:2").report("start")
        self.assertEqual(rex.ask("ping")["id"], rex.ids)
        rex.ask("block.close", block_id="block:1")
        self.assertEqual(rex.children(), [other["pid"]])

    def test_hubble_itself(self):
        rex = self.rex(program=None)
        # The probe needs a real terminal to answer it.
        rex.create(options={"trust": 1, "format": "png8", "fps": 30, "seed": 3, "scale": 0.125})
        terminal = rex.open()
        frame = b"\x1b[?2026l"
        until(lambda: terminal.output.count(frame) > 5, "some frames")
        terminal.frame(WATCHED, b"\0")
        time.sleep(0.6)
        held = len(terminal.output)
        time.sleep(0.6)
        self.assertEqual(len(terminal.output), held, "output while nobody watches")
        terminal.frame(WATCHED, b"\1")
        until(lambda: len(terminal.output) > held, "more frames")
        terminal.press(b"n", action="new_course")
        until(lambda: terminal.output.count(b"\x1b[?1049h") == 2, "a second flight")
        self.assertLess(terminal.output.index(b"\x1b[?1049l"), terminal.output.rindex(b"\x1b[?1049h"))
        time.sleep(0.8)  # Hubble ignores keys for its first half second.
        terminal.press(b"x")
        self.assertEqual(rex.closed()["count"], len(terminal.output))
        self.assertIn(b"\x1b[?1049l", terminal.output[-200:])


if __name__ == "__main__":
    unittest.main()
