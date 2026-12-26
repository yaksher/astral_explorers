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
        work = 15_000 if frame == 1 else 1000
        start = 0
        if scene == "Transfer" and frame >= 118:
            work = (period, 2 * period, 2 * period + 1)[frame - 118]
            if frame == 120:
                start = period
        finish = start + work
        deadline = max(0, finish - period)
        rows.append(list(map(str, (scene, frame, 1011, int(staged), starts, hits, work, work,
                                   start, finish, deadline, rebased))))
    return rows


def log(rows, test=worker.TEST):
    return ("running 1 test\n" + ",".join(worker.FIELDS) + "\n"
            + "\n".join(",".join(row) for row in rows)
            + f"\ntest {test} ... ok\ntest result: ok. 1 passed; 0 failed\n")


def staging_rows():
    rows = []
    finish = 0
    for frame in range(1, 361):
        staged = frame >= 110
        starts = int(staged)
        hits = frame - 109 if staged else 0
        work = {110: 90_000, 111: 40_000}.get(frame, 1000)
        start = max(0, finish - worker.PERIOD_US)
        finish = start + work
        rows.append(list(map(str, ("Launch", frame, 1011, int(staged), starts, hits,
                                   work, work, start, finish, max(0, finish - worker.PERIOD_US), 0))))
    return rows


class WorkerPairsTest(unittest.TestCase):
    def test_staging_windows_validation_and_report(self):
        rows = staging_rows()
        self.assertEqual(worker.parse_log(log(rows, worker.STAGING_TEST), staging=True), rows)
        with self.assertRaisesRegex(ValueError, "successful live-worker test"):
            worker.parse_log(log(rows), staging=True)
        run = worker.validate(rows, staging=True)
        self.assertEqual(len(run["Launch"]), 360)
        report = io.StringIO()
        worker.report({side: [run, run] for side in worker.SIDES}, report)
        summary = list(csv.DictReader(io.StringIO(report.getvalue())))
        self.assertEqual({row["scene"] for row in summary}, {"Staging"})
        for row in summary:
            self.assertEqual(row["warm_frames"], "500")
            self.assertEqual(row["first_wall_max_us"], "90000.000")
            self.assertEqual(row["max_wall_us"], "90000.000")
            self.assertEqual(row["wall_over_1_60s"], "2")
            self.assertEqual(row["wall_over_1_30s"], "2")
            self.assertEqual(row["wall_p95_us"], "1000.000")
        paired = io.StringIO()
        worker.report_paired({side: [run, run] for side in worker.SIDES}, paired)
        pairs = list(csv.DictReader(io.StringIO(paired.getvalue())))
        self.assertEqual(len(pairs), 6)
        self.assertEqual({row["scene"] for row in pairs}, {"Staging"})

    def test_staging_rejects_truncation_and_invalid_late_frames(self):
        rows = staging_rows()
        for bad in (rows[:-1], rows[:299], [*rows[:-1], rows[-2]]):
            with self.assertRaises(ValueError):
                worker.parse_log(log(bad, worker.STAGING_TEST), staging=True)
        for column, value in ((3, "0"), (5, "0"), (10, "1")):
            bad = staging_rows()
            bad[-1][column] = value
            with self.assertRaises(ValueError):
                worker.validate(bad, staging=True)
        with self.assertRaises(ValueError):
            worker.validate(rows)
        with self.assertRaises(ValueError):
            worker.validate(fixture_rows(), staging=True)

    def test_staging_capture_and_readback(self):
        result = subprocess.CompletedProcess([], 0, stdout=log(staging_rows(), worker.STAGING_TEST))
        with tempfile.TemporaryDirectory() as tmp, patch.object(
                worker.subprocess, "run", return_value=result) as run, patch("sys.stderr", io.StringIO()):
            path = Path(tmp) / "staging.csv.gz"
            worker.capture(path, ("old", "new"), 2, 235002, staging=True)
            self.assertTrue(all(call.args[0][1:] == list(worker.STAGING_COMMAND)
                                for call in run.call_args_list))
            with worker.series(path, "rt") as stream:
                runs = worker.load(stream, staging=True)
            self.assertEqual([len(runs[side]) for side in worker.SIDES], [2, 2])
            self.assertEqual(len(runs["after"][1]["Launch"]), 360)
            with worker.series(path, "rt") as stream, self.assertRaises(ValueError):
                worker.load(stream)
            argv = ["worker_pairs.py", str(path), "--staging"]
            with patch("sys.argv", argv), patch("sys.stdout", io.StringIO()) as out:
                worker.main()
                summaries = csv.DictReader(io.StringIO(out.getvalue()))
                self.assertEqual([row["scene"] for row in summaries], ["Staging", "Staging"])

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
        # The final tick cannot start before the previous publication.
        rows[worker.KEYS.index(("Transfer", 120))][6:11] = ["1000", "1000", "0", "1000", "0"]
        with self.assertRaisesRegex(ValueError, "overlapping"):
            worker.validate(rows)

    def test_regular_publications_after_a_late_start(self):
        rows = fixture_rows()
        for row in rows:
            if row[0] == "Low":
                row[6:11] = ["1000", "1000", "40000", "41000", str(41000 - worker.PERIOD_US)]
        run = worker.validate(rows)
        out = io.StringIO()
        worker.report({side: [run, run] for side in worker.SIDES}, out)
        low = next(row for row in csv.DictReader(io.StringIO(out.getvalue())) if row["scene"] == "Low")
        self.assertEqual(low["deadline_misses"], "238")
        self.assertEqual(low["finish_over_1_30s"], "238")
        self.assertEqual(low["gaps_over_1_30s"], "0")
        self.assertEqual(low["max_gap_us"], "16666.667")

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
            self.assertEqual(transfer["max_lateness_us"], "33334.333")
            self.assertEqual(transfer["rebased_runs"], "0")
            self.assertEqual(transfer["finish_p95_us"], "1000.000")
            self.assertEqual(transfer["finish_p99_us"], "33333.333")
            self.assertEqual(transfer["finish_over_1_30s"], "2")
            self.assertEqual(transfer["max_wall_us"], "33334.333")
            self.assertEqual(transfer["max_finish_us"], "50001.000")
            self.assertEqual(transfer["first_wall_max_us"], "15000.000")
            self.assertEqual(transfer["gaps_over_1_30s"], "2")
            self.assertEqual(transfer["max_gap_us"], "33334.334")
            self.assertEqual(rows[side, "Launch"]["max_wall_us"], "15000.000")
            self.assertEqual(rows[side, "Approach"]["rebased_runs"], "2")
            self.assertEqual(rows[side, "Recovery"]["warm_frames"], "238")

    def test_paired_recovery_excludes_first_contact_and_includes_start_lag(self):
        rows = fixture_rows()
        for row, (scene, frame) in zip(rows, worker.KEYS):
            if scene == "Approach" and frame >= 114:
                work = {114: 14_000, 115: 10_000}.get(frame, 1000)
                start = 250
                finish = start + work
                row[6:11] = map(str, (work, work, start, finish, max(0, finish - worker.PERIOD_US)))
        run = worker.validate(rows)
        out = io.StringIO()
        worker.report_paired({side: [run, run] for side in worker.SIDES}, out)
        reader = csv.DictReader(io.StringIO(out.getvalue()))
        self.assertEqual(reader.fieldnames, ["scene", "clock", "pairs", "stat", "before_us", "after_us",
                                             "paired_change_pct", "ci_low_pct", "ci_high_pct"])
        results = list(reader)
        clocks = ("cpu", "wall", "finish")
        stats = ("p95", "p99")
        scenes = [scene for scene, _ in worker.SCENES] + ["Recovery"]
        self.assertEqual(len(results), 30)
        self.assertEqual({(row["scene"], row["clock"], row["stat"]) for row in results},
                         {(scene, clock, stat) for scene in scenes for clock in clocks for stat in stats})
        for row in results:
            self.assertEqual(row["pairs"], "2")
            self.assertEqual(tuple(float(row[field]) for field in
                                   ("paired_change_pct", "ci_low_pct", "ci_high_pct")), (0, 0, 0))
            if row["scene"] == "Recovery":
                expected = 1250 if row["clock"] == "finish" else 1000
                self.assertEqual(float(row["before_us"]), expected)
                self.assertEqual(float(row["after_us"]), expected)


if __name__ == "__main__":
    unittest.main()
