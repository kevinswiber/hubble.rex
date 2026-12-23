"""Check the comparison independently of a desktop, tablet or terminal."""
from collections import Counter
import csv
from io import StringIO
from pathlib import Path
import tempfile
import unittest

from png8_reader import compact_palette, decode_png, field_palette, gradient_palette, marker_green
from tablet_focus import HEADER, report, summarize
from tablet_palette import fit
import tablet_resolution as resolution
import tablet_tones as tones
from test_shm_png8 import png


class TabletFocus(unittest.TestCase):
    def test_larger_report_holds_the_preferred_size_and_checks_the_two_larger_grids(self):
        lines = [resolution.HEADER]
        for tick in range(898):
            for scale, w, h in [(0.2925, 390, 527), (0.333, 444, 599), (0.375, 500, 675)]:
                lines.append(f"{tick},{scale},{w},{h},0,{w}")
        with self.assertRaises(ValueError):
            resolution.read_report(iter(lines))
        out = StringIO()
        resolution.summarize(resolution.read_report(iter(lines), resolution.LARGER), out)
        rows = list(csv.DictReader(StringIO(out.getvalue())))
        self.assertEqual([(row["scale"], row["width"], row["height"]) for row in rows[:3]],
                         [("0.2925", "390", "527"), ("0.333", "444", "599"), ("0.375", "500", "675")])
        self.assertEqual(rows[2]["inline_bytes"], str(898 * 500))

    def test_resolution_compares_the_same_camera_ticks_and_a_rolling_peak(self):
        lines = [resolution.HEADER]
        for tick in range(898):
            for scale, w, h in [(0.21875, 291, 394), (0.25, 333, 450), (0.2925, 390, 527)]:
                length = w + int(711 <= tick < 741)
                lines.append(f"{tick},{scale},{w},{h},0,{length}")
        out = StringIO()
        resolution.summarize(resolution.read_report(iter(lines)), out)
        rows = list(csv.DictReader(StringIO(out.getvalue())))
        self.assertEqual(len(rows), 15)
        self.assertEqual(rows[2]["inline_bytes"], str(898 * 390 + 30))
        self.assertEqual(rows[-1]["peak_30_bytes"], str(30 * 391))
        self.assertEqual(rows[-1]["peak_start_tick"], "711")
        for broken in (lines[:-1], lines + [lines[1]], lines[:2] + lines[3:],
                       lines[:3] + [lines[3].replace("390", "333")] + lines[4:],
                       lines[:1] + ["0,0.21875,291,394,0,0"] + lines[2:]):
            with self.assertRaises(ValueError):
                resolution.read_report(iter(broken))

    def test_tone_report_counts_sparse_pairs_without_inventing_a_peak_second(self):
        lines = [tones.HEADER]
        for seed, starts in [(3, range(0, 898, 10)), (391, tones.SPARSE)]:
            ticks = range(898) if seed == 3 else [t+d for t in starts for d in (0, 1)]
            for tick in ticks:
                scores = "3,12,2," if tick in starts else "3,12,2,7" if tick-1 in starts else ",,,"
                for name in ("large", "compact", "gradient"):
                    lines.append(f"{seed},{tick},{name},0,100,{scores}")
        output = StringIO()
        tones.summarize(tones.read_report(iter(lines)), output)
        report = list(csv.DictReader(StringIO(output.getvalue())))
        self.assertEqual(len(report), 18)
        self.assertEqual(report[0]["peak_30_bytes"], "3000")
        self.assertEqual(report[0]["jumps"], "360")
        self.assertEqual(report[0]["change_sq"], "630")
        self.assertEqual(report[-1]["pairs"], "11")
        self.assertEqual(report[-1]["peak_30_bytes"], "")
        self.assertEqual(report[-1]["inline_bytes"], "2200")
        for broken in (lines[:-1], lines + [lines[-1]], lines[:3] + lines[4:],
                       lines[:2] + [lines[2].replace(",12,", ",10,")] + lines[3:],
                       lines[:1] + [lines[1] + "7"] + lines[2:]):
            with self.assertRaises(ValueError):
                tones.read_report(iter(broken))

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

    def test_gradient_adds_pairs_only_to_the_unprotected_part_of_compact(self):
        palette = gradient_palette()
        self.assertEqual(palette[:360], compact_palette())
        self.assertEqual(len(palette), 252 * 3)
        self.assertEqual(palette[360:366], bytes([133, 121, 123, 141, 129, 131]))
        good = png(bytes([0, 0, 251, 0, 1, 0]), palette=palette)
        bad = png(bytes([0, 0, 252, 0, 1, 0]), palette=palette)
        self.assertEqual(decode_png(good, indexed=True, expected_palette=palette)[1], palette)
        with self.assertRaisesRegex(ValueError, "palette"):
            decode_png(good, indexed=True, expected_palette=compact_palette())
        with self.assertRaisesRegex(ValueError, "index outside"):
            decode_png(bad, indexed=True, expected_palette=palette)

    def test_camera_marks_read_the_green_channel_at_all_palette_sizes(self):
        for palette in (compact_palette(), gradient_palette(), field_palette()):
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
