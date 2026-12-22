"""Check the comparison independently of a desktop, tablet or terminal."""
from collections import Counter
import csv
from io import StringIO
from pathlib import Path
import tempfile
import unittest

from png8_reader import compact_palette, decode_png, field_palette, marker_green
from tablet_focus import HEADER, report, summarize
from tablet_palette import fit
from test_shm_png8 import png


class TabletFocus(unittest.TestCase):
    def test_map_keeps_black_and_highlights(self):
        raw = field_palette()
        counts = Counter({i: (i + 2) ** 2 for i in range(256)})
        self.assertEqual(fit(counts, 256), bytes(range(256)) + raw)
        with self.assertRaises(ValueError):
            fit(counts, 53)
        data = fit(counts)
        mapping, palette = data[:256], data[256:]
        self.assertEqual(set(mapping), set(range(120)))
        self.assertEqual(len(palette), 360)
        for i, j in enumerate(mapping):
            old = raw[3*i:3*i+3]
            if i == 0 or sum(old) >= 576:
                self.assertEqual(palette[3*j:3*j+3], old)

    def test_short_palette_requires_opt_in_and_valid_indices(self):
        palette = compact_palette()
        good = png(bytes([0, 0, 119, 0, 1, 0]), palette=palette)
        bad = png(bytes([0, 0, 120, 0, 1, 0]), palette=palette)
        self.assertEqual(decode_png(good, indexed=True, expected_palette=palette)[1], palette)
        with self.assertRaisesRegex(ValueError, "palette"):
            decode_png(good, indexed=True)
        with self.assertRaisesRegex(ValueError, "index outside"):
            decode_png(bad, indexed=True, expected_palette=palette)

    def test_camera_marks_read_the_green_channel_at_both_palette_sizes(self):
        for palette in (compact_palette(), field_palette()):
            ids = bytes(range(len(palette) // 3))
            self.assertEqual(marker_green(palette, ids), palette[1::3])

    def test_peak_can_cross_a_ten_second_boundary(self):
        lines = [HEADER]
        for i in range(898):
            metrics = "1,2,3" if i % 10 == 1 else ",,"
            lines.append(f"{i},base,0,{5 if 282 <= i < 312 else 1},0,{metrics}")
        with tempfile.TemporaryDirectory() as path:
            source = Path(path) / "output"
            source.write_text("\n".join(lines))
            output = StringIO()
            summarize(report(source, ("base",)), output)
            rows = list(csv.DictReader(StringIO(output.getvalue())))
            self.assertEqual(rows[0]["peak_start_tick"], "282")
            self.assertEqual(rows[0]["peak_30_bytes"], "150")
            self.assertEqual(rows[0]["step_sq"], "270")
            self.assertEqual(rows[-1]["pairs"], "12")
            for broken in (lines[:-1], lines[:4] + lines[5:], lines[:2] + ["1,base,0,1,0,,,"] + lines[3:]):
                source.write_text("\n".join(broken))
                with self.assertRaises(ValueError):
                    report(source, ("base",))
