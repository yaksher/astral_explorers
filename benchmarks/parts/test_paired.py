from pathlib import Path
import tempfile
import unittest

import paired


def rows(cases=paired.EXPECTED):
    yield list(paired.HEADER)
    for pair, first in enumerate((0, 1)):
        for build in (first, 1 - first):
            for case, metric in sorted(cases):
                n = 401 if metric in ("rows", "check", "weld", "bus", "coast") else 101
                samples = " ".join(str(10 * i + build) for i in range(n, 0, -1))
                yield [str(pair), str(first), str(build), case, metric, "8", "cafebabef00dfeed", "4", samples]


class TimingSeries(unittest.TestCase):
    def test_identical_binaries_stop_before_capture(self):
        with tempfile.TemporaryDirectory() as temp:
            a, b, out = (Path(temp) / f for f in ("a", "b", "out"))
            a.write_bytes(b"baseline")
            b.write_bytes(a.read_bytes())
            with self.assertRaisesRegex(ValueError, "identical executables"):
                paired.collect(out, [a, b, a, b], 2)
            self.assertFalse(out.exists())

    def test_reversed_pairs_and_nearest_rank(self):
        a, b = paired.read_blocks(rows())
        self.assertEqual(a, b)
        self.assertEqual(a["lander", "pulse"], [[510, 960, 1000], [511, 961, 1001]])
        self.assertEqual(a["yard", "weld"], [[2010, 3810, 3970], [2011, 3811, 3971]])

    def test_cut_recording_has_its_own_complete_set_of_cases(self):
        data = list(rows(paired.CUTS))
        a, b = paired.read_blocks(iter(data))
        self.assertEqual(a, b)
        self.assertEqual(a["private", "craft_cut"], [[510, 960, 1000], [511, 961, 1001]])
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(iter(data[:-1]))
        data[-1][4] = "forecast"
        with self.assertRaisesRegex(ValueError, "invalid workload"):
            paired.read_blocks(iter(data))

    def test_output_and_work_must_match_across_blocks(self):
        for field, value in [(5, "7"), (6, "dabebabef00dfeed"), (7, "5")]:
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "mismatch"):
                data = list(rows())
                data[-1][field] = value
                paired.read_blocks(iter(data))

    def test_solar_recording_requires_both_bus_and_flight(self):
        data = list(rows(paired.SOLAR))
        a, b = paired.read_blocks(iter(data))
        self.assertEqual(a, b)
        self.assertEqual(a["earth", "coast"], [[2010, 3810, 3970], [2011, 3811, 3971]])
        with self.assertRaisesRegex(ValueError, "incomplete"):
            paired.read_blocks(row for row in data if row[4] != "coast")

    def test_missing_duplicate_or_unpaired(self):
        data = list(rows())
        for broken in (data[:1], data[:-1], data + data[-1:], data[:1] + data[2:]):
            with self.assertRaises(ValueError):
                paired.read_blocks(iter(broken))

    def test_bad_times_and_build_order(self):
        for field, value in [(1, "0"), (2, "1"), (8, "2 3"), (8, "-1 " * 401)]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                data = list(rows())
                data[-1][field] = value
                paired.read_blocks(iter(data))


if __name__ == "__main__":
    unittest.main()
