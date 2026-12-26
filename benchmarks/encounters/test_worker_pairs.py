"""Synthetic tests for the live FLEET worker archive and report."""

import csv
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import worker_pairs as worker


def fixture_rows():
    period = worker.PERIOD_US
    rows = []
    for scene, frame in worker.KEYS:
        staged = scene == "Launch" and frame >= 110
        approach = scene == "Approach"
        starts = int(staged or approach and frame == 114)
        hits = frame - 109 if staged else int(approach and frame >= 114)
        rebased = int(staged or approach and frame >= 114)
        work = 1000
        if scene == "Transfer" and frame <= 4:
            work = (100_000, period, 2 * period, 2 * period + 1)[frame - 1]
        deadline = max(0, work - period)
        rows.append(list(map(str, (scene, frame, 1011, int(staged), starts, hits, work, work,
                                   0, work, deadline, rebased))))
    return rows


def log(rows):
    return ("running 1 test\n" + ",".join(worker.FIELDS) + "\n"
            + "\n".join(",".join(row) for row in rows)
            + f"\ntest {worker.TEST} ... ok\ntest result: ok. 1 passed; 0 failed\n")


class WorkerPairsTest(unittest.TestCase):
    def test_parse_scenes_and_impacts(self):
        rows = fixture_rows()
        parsed = worker.parse_log(log(rows))
        self.assertEqual(parsed, rows)
        groups = worker.validate(parsed)
        self.assertEqual([len(group) for group in groups.values()], [120, 120, 120, 233])
        self.assertEqual(groups["Launch"][-1]["hits"], 11)
        self.assertEqual(groups["Approach"][112]["hits"], 0)
        self.assertEqual(groups["Approach"][113]["hits"], 1)

    def test_reject_bad_frames_deadlines_and_rebases(self):
        rows = fixture_rows()
        for broken in (rows[:-1], [rows[1], rows[0], *rows[2:]]):
            with self.assertRaises(ValueError):
                worker.parse_log(log(broken))

        for key, column, value in ((("Transfer", 2), 10, "1"), (("Approach", 115), 11, "0"),
                                   (("Low", 1), 11, "2"), (("Launch", 110), 3, "0")):
            with self.subTest(key=key, column=column):
                bad = fixture_rows()
                bad[worker.KEYS.index(key)][column] = value
                with self.assertRaises(ValueError):
                    worker.parse_log(log(bad))

    def test_balanced_capture_readback_and_budget(self):
        result = subprocess.CompletedProcess([], 0, stdout=log(fixture_rows()))
        with tempfile.TemporaryDirectory() as tmp, patch.object(
                worker.subprocess, "run", return_value=result) as run, patch("sys.stderr", io.StringIO()):
            path = Path(tmp) / "worker.csv.gz"
            worker.capture(path, ("old", "new"), 2, 235002)
            calls = [call.args[0] for call in run.call_args_list]
            self.assertEqual(calls[:2], calls[2:][::-1])
            self.assertEqual({Path(cmd[0]).name for cmd in calls}, {"old", "new"})
            self.assertTrue(all(cmd[1:] == list(worker.COMMAND) for cmd in calls))
            with worker.series(path, "rt") as stream:
                archive = stream.read()

        lines = archive.splitlines()
        first = lines[1: 1 + 2 * len(worker.KEYS)]
        unbalanced = "\n".join([lines[0], *first, *("2" + row[1:] for row in first)])
        with self.assertRaisesRegex(ValueError, "balanced pairs"):
            worker.load(io.StringIO(unbalanced))

        report = io.StringIO()
        worker.report(worker.load(io.StringIO(archive)), report)
        rows = {(row["side"], row["scene"]): row for row in csv.DictReader(io.StringIO(report.getvalue()))}
        for side in worker.SIDES:
            transfer = rows[side, "Transfer"]
            self.assertEqual(transfer["warm_frames"], "238")
            for clock in ("cpu", "wall"):
                self.assertEqual(transfer[f"{clock}_over_1_60s"], "4")
                self.assertEqual(transfer[f"{clock}_over_1_30s"], "2")
                self.assertEqual(transfer[f"{clock}_p95_us"], "1000.000")
                self.assertEqual(transfer[f"{clock}_p99_us"], "33333.333")
            self.assertEqual(transfer["deadline_misses"], "4")
            self.assertEqual(transfer["max_lateness_us"], "16667.667")
            self.assertEqual(transfer["rebased_runs"], "0")
            self.assertEqual(rows[side, "Approach"]["rebased_runs"], "2")
            self.assertEqual(rows[side, "Recovery"]["warm_frames"], "238")


if __name__ == "__main__":
    unittest.main()
