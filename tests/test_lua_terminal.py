"""Check that redirection leaves the Lua saver's controlling terminal alone."""

import errno
import os
import pty
import select
import signal
import termios
import unittest
from pathlib import Path


class LuaTerminal(unittest.TestCase):
    def test_redirected_streams(self):
        script = Path(__file__).resolve().parents[1] / "hubble-hd.lua"
        for stream in (0, 1):
            with self.subTest(stream=stream):
                child, master = pty.fork()
                if child == 0:
                    os.read(0, 1)  # Wait for the parent to save the original mode.
                    os.dup2(os.open(os.devnull, os.O_RDWR), stream)
                    os.execlp("luajit", "luajit", str(script))
                try:
                    before = termios.tcgetattr(master)
                    os.write(master, b"\n")
                    output = bytearray()
                    while select.select([master], [], [], 2)[0]:
                        try:
                            data = os.read(master, 4096)
                        except OSError as error:
                            if error.errno != errno.EIO:  # Linux PTY EOF
                                raise
                            break
                        if not data:
                            break
                        output.extend(data)
                    else:
                        os.kill(child, signal.SIGKILL)
                    _, status = os.waitpid(child, 0)
                    self.assertEqual(os.waitstatus_to_exitcode(status), 1, output)
                    self.assertEqual(termios.tcgetattr(master), before)
                    self.assertIn(b"standard input and output must be terminals", output)
                    self.assertNotIn(b"\x1b", output)
                finally:
                    os.close(master)


if __name__ == "__main__":
    unittest.main()
