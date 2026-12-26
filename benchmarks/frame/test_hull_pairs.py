import csv
import io
import unittest
from unittest.mock import patch

import hull_pairs as hull


def fixture(scale=1, clock=100):
    rows = []
    for count in hull.HULLS:
        for frame in range(hull.FRAMES):
            n = count - frame // 8 % 2
            draws = (n + 1) // 2 if frame % 8 < 4 else n // 2
            rows.append(dict(zip(hull.RAW, (count, frame, int(frame % 8 == 0), draws,
                                           n * 20 * scale, n * 30 * scale, clock, clock))))
    return rows


def output(rows):
    stream = io.StringIO()
    stream.write("running 1 test\ntest spatial::hull_workload::retained_hull_workload ... ")
    stream.write(",".join(hull.RAW) + "\n")
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerows([row[k] for k in hull.RAW] for row in rows)
    stream.write("ok\ntest result: ok. 1 passed; 0 failed\n")
    return stream.getvalue()


class HullPairsTest(unittest.TestCase):
    def test_baseline_log_shape(self):
        rows = fixture()
        self.assertEqual(hull.parse_output(output(rows)), rows)

    def test_different_meshes_same_draw_work(self):
        before, after = fixture(), fixture(scale=2)
        canonical = {}
        hull.check_side(canonical, before, "before")
        hull.check_side(canonical, after, "after")
        hull.check_side(canonical, fixture(scale=2), "after")
        with self.assertRaises(ValueError):
            hull.check_side(canonical, fixture(), "after")
        after[3]["draws"] += 1
        with self.assertRaises(ValueError):
            hull.validate(after)

    def test_malformed_or_missing_rows(self):
        text = output(fixture())
        lines = text.splitlines()
        index = 10
        for bad in (lines[:index] + ["bad,row"] + lines[index + 1:],
                    lines[:index] + [""] + lines[index + 1:],
                    lines[:index] + lines[index + 1:],
                    lines[:index] + [lines[index], *lines[index:]],
                    lines[:-1] + ["test result: FAILED."]):
            with self.subTest(line=bad[index]), self.assertRaises(ValueError):
                hull.parse_output("\n".join(bad))

    def test_zero_clock_and_side_peaks(self):
        before, after = fixture(clock=0), fixture(scale=2, clock=0)
        hull.validate(before)
        hull.validate(after)
        with patch.object(hull, "PAIRS", 2):
            runs = {(pair, side): rows for pair in (1, 2)
                    for side, rows in (("before", before), ("after", after))}
            stream = io.StringIO()
            hull.report(runs, stream)
        rows = list(csv.DictReader(io.StringIO(stream.getvalue())))
        self.assertEqual(len(rows), 24)
        for row in rows:
            self.assertEqual(row["paired_change_pct"], "")
            self.assertEqual(row["ci_low_pct"], "")
            self.assertEqual(row["ci_high_pct"], "")
            self.assertEqual(int(row["after_peak_vertices"]), 2 * int(row["before_peak_vertices"]))
            self.assertEqual(int(row["after_peak_indices"]), 2 * int(row["before_peak_indices"]))


if __name__ == "__main__":
    unittest.main()
