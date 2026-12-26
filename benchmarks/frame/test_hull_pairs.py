import csv
import contextlib
import gzip
import io
from pathlib import Path
import subprocess
import tempfile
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
    def capture_fixture(self, path, live=False):
        def run(command, **kwargs):
            rows = fixture(scale=2 if Path(command[0]).name == "after" else 1)
            return subprocess.CompletedProcess(command, 0, stdout=output(rows))

        argv = ["hull_pairs.py", *(["--live"] if live else []), "before", "after", str(path)]
        with patch.object(hull, "PAIRS", 2), patch.object(hull.sys, "argv", argv), patch.object(
                hull.subprocess, "run", side_effect=run) as process, patch.object(hull, "report"), \
                contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(hull.main(), 0)
        return process.call_args_list

    def test_live_and_default_dispatch(self):
        with tempfile.TemporaryDirectory() as tmp:
            for live, test in ((False, "spatial::hull_workload::retained_hull_workload"),
                               (True, "spatial::hull_workload::live_hull_workload")):
                calls = self.capture_fixture(Path(tmp) / f"{live}.csv.gz", live)
                self.assertEqual(len(calls), 4)
                for call in calls:
                    self.assertEqual(call.args[0][1:], ["--ignored", "--exact", "--nocapture", test])

    def test_live_archive_rejects_corruption(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(hull, "PAIRS", 2):
            path = Path(tmp) / "live.csv.gz"
            self.capture_fixture(path, live=True)
            with gzip.open(path, "rt", newline="") as stream:
                rows = list(csv.DictReader(stream))
            self.assertEqual(len(hull.read(path)), 4)
            wrong_order = [dict(row) for row in rows]
            wrong_order[0]["side"] = "after" if rows[0]["side"] == "before" else "before"
            missing = rows[:10] + rows[11:]
            changed = [dict(row) for row in rows]
            for row in changed:
                if row["pair"] == "2" and row["side"] == "before":
                    row["vertices"] = str(int(row["vertices"]) * 3)
            for bad in (wrong_order, missing, changed):
                with gzip.open(path, "wt", newline="") as stream:
                    writer = csv.DictWriter(stream, hull.HEADER)
                    writer.writeheader()
                    writer.writerows(bad)
                with self.assertRaises(ValueError):
                    hull.read(path)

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
