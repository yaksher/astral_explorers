from pathlib import Path
import tempfile
import unittest

import paired


def rows():
    yield list(paired.HEADER)
    for pair, first in enumerate((0, 1)):
        for build in (first, 1 - first):
            for case, metric in sorted(paired.EXPECTED):
                n = 101 if metric in paired.FEED else 401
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

    def test_output_and_work_must_match_across_blocks(self):
        for field, value in [(5, "7"), (6, "dabebabef00dfeed"), (7, "5")]:
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "mismatch"):
                data = list(rows())
                data[-1][field] = value
                paired.read_blocks(iter(data))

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
