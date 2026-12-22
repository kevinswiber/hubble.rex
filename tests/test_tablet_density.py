"""Verify that the comparison keeps camera positions and upload limits paired."""

import csv
from io import StringIO
from pathlib import Path
import tempfile
import unittest

from tablet_density import HEADER, image, read_report, summarize
from test_shm_png8 import png


def report():
    yield "running 1 test\n"
    yield ",".join(HEADER) + "\n"
    for pct in (100, 75, 50):
        for tick in range(898):
            size = 62500 if 690 <= tick < 810 else 62501
            yield f"{tick},{pct},0,{size},1,{pct},0\n"
    yield "ok\n"


class Density(unittest.TestCase):
    def test_count_exact_budget_and_exclusive_window(self):
        output = StringIO()
        summarize(read_report(report()), output)
        rows = list(csv.DictReader(StringIO(output.getvalue())))
        self.assertEqual(len(rows), 15)
        self.assertEqual([int(row["fit_62500"]) for row in rows[::3]], [120, 0, 0, 120, 120])
        self.assertEqual([int(row["png8_white"]) for row in rows[-3:]], [12000, 9000, 6000])

    def test_do_not_shift_or_drop_unpaired_poses(self):
        lines = list(report())
        for broken in (lines[:-2], lines[1:5] + lines[6:], lines[:5] + lines[4:]):
            with self.assertRaises(ValueError):
                read_report(iter(broken))

    def test_reject_image_from_a_different_pose(self):
        with tempfile.TemporaryDirectory() as directory:
            frames = Path(directory)
            raw = png(bytes(292 * 394), size=(291, 394))
            (frames / "sky-74-100.png").write_bytes(raw)
            with self.assertRaisesRegex(ValueError, "does not match"):
                image(frames, {"camera_tick": 74, "crowd_pct": 100, "png8_crc32": 0})
