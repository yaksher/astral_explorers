import csv
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import fleet
import fleet_compare as compare
from test_fleet import fixture


def archive(recovery=False, warp=False, firsts=("before", "after"), assembly_warp=False):
    stream = io.StringIO()
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(compare.HEADER)
    for pair, first in enumerate(firsts, 1):
        for side in (first, "after" if first == "before" else "before"):
            workload = ([(scene, d) for d in (9, 500, 1000)
                         for scene in ("StackStep", "StackCruise", "StackReverse", "StackSeek")]
                        if assembly_warp else [(scene, d) for d in (9, 500, 1000)
                         for scene in ("Step", "Cruise", "Reverse", "Seek")]
                        if warp else fleet.groups(recovery))
            for scene, distant in workload:
                first_frame = fleet.first_frame(recovery)
                for frame in range(first_frame, first_frame + 120):
                    value = 100000 if frame == first_frame else frame * (1 if side == "before" else 2)
                    writer.writerow((pair, first, side, scene, distant, frame, value, value))
    return stream.getvalue()


class FleetCompareTest(unittest.TestCase):
    def setUp(self):
        quiet = patch("sys.stderr", new_callable=io.StringIO)
        quiet.start()
        self.addCleanup(quiet.stop)

    def test_load_and_report(self):
        runs, pairs = compare.load(io.StringIO(archive()))
        self.assertEqual(pairs, 2)
        self.assertEqual(len(runs[1, "before", "Transfer", 0]["cpu_us"]), 119)
        self.assertEqual(max(runs[1, "before", "Transfer", 0]["cpu_us"]), 120)
        runs[1, "before", "Transfer", 0]["wall_us"] = [0.] * 119
        out = io.StringIO()
        compare.report(runs, pairs, out)
        rows = list(csv.DictReader(io.StringIO(out.getvalue())))
        self.assertEqual(len(rows), 8 * 2 * 4)
        p95 = next(r for r in rows if r["stat"] == "p95")
        self.assertEqual(p95["paired_change_pct"], "+100.00")
        self.assertEqual(p95["ci_low_pct"], "+100.00")
        self.assertEqual(p95["ci_high_pct"], "+100.00")
        self.assertEqual(p95["pairs"], "2")
        self.assertEqual(p95["before_us"], "115.000")
        self.assertEqual(rows[5]["paired_change_pct"], "")
        self.assertEqual(rows[5]["after_us"], "230.000")

    def test_recovery_archive_and_mode(self):
        text = archive(recovery=True)
        runs, pairs = compare.load(io.StringIO(text), recovery=True)
        samples = runs[1, "before", "Approach", 1000]["cpu_us"]
        self.assertEqual((len(samples), samples[0], samples[-1]), (119, 115, 233))
        out = io.StringIO()
        compare.report(runs, pairs, out, recovery=True)
        rows = list(csv.DictReader(io.StringIO(out.getvalue())))
        self.assertEqual(len(rows), 2 * 2 * 4)
        with self.assertRaises(ValueError):
            compare.load(io.StringIO(text))
        with self.assertRaises(ValueError):
            compare.load(io.StringIO(archive()), recovery=True)

    def test_budget_counts_warm_frames_by_side_and_clock(self):
        thresholds = (5000, 5001, 7000, 7001, 16666.666, 16666.667, 33333.333, 33333.334)
        limit_fields = ("over_5ms", "over_7ms", "over_1_60s", "over_1_30s")
        for recovery in (False, True):
            with self.subTest(recovery=recovery), tempfile.TemporaryDirectory() as tmp:
                source = csv.DictReader(io.StringIO(archive(recovery=recovery)))
                path = Path(tmp) / "pairs.csv"
                with path.open("w", newline="") as stream:
                    writer = csv.DictWriter(stream, fieldnames=source.fieldnames)
                    writer.writeheader()
                    for row in source:
                        frame = int(row["frame"]) - fleet.first_frame(recovery)
                        if row["scene"] == "Approach" and row["distant"] == "1000":
                            if row["side"] == "before" and 1 <= frame <= len(thresholds):
                                row["cpu_us"] = thresholds[frame - 1]
                            if row["side"] == "after" and frame == 1:
                                row["wall_us"] = 40000
                        writer.writerow(row)
                args = ["fleet_compare.py", str(path), "--budget"]
                if recovery:
                    args.append("--recovery")
                with patch("sys.argv", args), patch("sys.stdout", new_callable=io.StringIO) as out:
                    self.assertEqual(compare.main(), 0)
                rows = list(csv.DictReader(io.StringIO(out.getvalue())))
                self.assertEqual(len(rows), len(fleet.groups(recovery)) * 4)
                for row in rows:
                    self.assertEqual(row["warm_frames"], "238")
                    cell = tuple(row[field] for field in ("side", "scene", "distant", "clock"))
                    expected = (0, 0, 0, 0)
                    if cell == ("before", "Approach", "1000", "cpu_us"):
                        expected = (14, 10, 6, 2)
                        self.assertEqual((row["p95_us"], row["p99_us"]), ("7000.000", "33333.333"))
                    if cell == ("after", "Approach", "1000", "wall_us"):
                        expected = (2, 2, 2, 2)
                    self.assertEqual(tuple(int(row[field]) for field in limit_fields), expected, cell)

    def test_warp_archive_and_capture(self):
        text = archive(warp=True)
        runs, pairs = compare.load(io.StringIO(text), warp=True)
        self.assertEqual(pairs, 2)
        self.assertEqual(len(runs[1, "before", "Reverse", 500]["cpu_us"]), 119)
        out = io.StringIO()
        compare.report(runs, pairs, out, warp=True)
        self.assertEqual(len(list(csv.DictReader(io.StringIO(out.getvalue())))), 12 * 2 * 4)
        lines = text.splitlines(keepends=True)
        for bad in ("".join(lines[:-1]), "".join(lines[:1] + [lines[2], lines[1]] + lines[3:]),
                    "".join(lines[:1 + 12 * 120]) + "".join(lines[1 + 24 * 120:]),
                    archive(warp=True, firsts=("before", "before"))):
            with self.assertRaises(ValueError):
                compare.load(io.StringIO(bad), warp=True)
        result = subprocess.CompletedProcess([], 0, stdout=fixture(warp=True))
        with tempfile.TemporaryDirectory() as tmp, patch.object(
                compare.subprocess, "run", return_value=result) as run:
            path = Path(tmp) / "warp.csv.gz"
            ref = Path(tmp) / "reference.csv"
            ref.write_text(result.stdout)
            compare.capture(path, compare.SIDES, 2, 123, ref, warp=True)
            self.assertEqual(run.call_count, 4)
            for call in run.call_args_list:
                self.assertEqual(call.args[0][1:], ["--ignored", "--nocapture", "--exact",
                                                   "flight::intercept::fixture::warp_ship_workload"])
            with compare.series(path, "rt") as stream:
                self.assertEqual(compare.load(stream, warp=True)[1], 2)
            with self.assertRaises(ValueError):
                compare.capture(Path(tmp) / "wrong.csv", compare.SIDES, 2, 123, ref)
        with self.assertRaises(ValueError):
            compare.load(io.StringIO(text))

    def test_assembly_warp_archive_and_capture(self):
        text = archive(assembly_warp=True)
        runs, pairs = compare.load(io.StringIO(text), assembly_warp=True)
        self.assertEqual(pairs, 2)
        self.assertEqual(len(runs[1, "before", "StackReverse", 500]["cpu_us"]), 119)
        for summarize in (compare.report, compare.report_budget):
            out = io.StringIO()
            summarize(runs, pairs, out, assembly_warp=True)
            self.assertIn("StackSeek", out.getvalue())
        with self.assertRaises(ValueError):
            compare.load(io.StringIO(text), warp=True)
        with self.assertRaises(ValueError):
            compare.load(io.StringIO(archive(warp=True)), assembly_warp=True)
        with self.assertRaises(ValueError):
            compare.load(io.StringIO("\n".join(text.splitlines()[:-1])), assembly_warp=True)
        result = subprocess.CompletedProcess([], 0, stdout=fixture(assembly_warp=True))
        with tempfile.TemporaryDirectory() as tmp, patch.object(
                compare.subprocess, "run", return_value=result) as run:
            path = Path(tmp) / "stack.csv.gz"
            ref = Path(tmp) / "reference.csv"
            ref.write_text(result.stdout)
            compare.capture(path, compare.SIDES, 2, 123, ref, after_reference=ref, assembly_warp=True)
            for call in run.call_args_list:
                self.assertEqual(call.args[0][1:], ["--ignored", "--nocapture", "--exact",
                                                   "flight::intercept::fixture::warp_assembly_workload"])
            with compare.series(path, "rt") as stream:
                self.assertEqual(compare.load(stream, assembly_warp=True)[1], 2)

    def test_assembly_warp_excludes_other_modes(self):
        for option in ("recovery", "publication", "warp", "writer"):
            with self.subTest(option=option), patch(
                    "sys.argv", ["fleet_compare.py", "unused", "--assembly-warp", "--" + option]):
                with self.assertRaises(SystemExit) as error:
                    compare.main()
                self.assertEqual(error.exception.code, 2)
                with self.assertRaisesRegex(ValueError, "--assembly-warp excludes"):
                    compare.capture(Path("unused"), compare.SIDES, 2, 1, assembly_warp=True,
                                    **{option: True})

    def test_warp_cli_excludes_other_modes(self):
        for option in ("--recovery", "--publication"):
            with self.subTest(option=option), patch("sys.argv", ["fleet_compare.py", "unused", "--warp", option]):
                with self.assertRaises(SystemExit) as error:
                    compare.main()
                self.assertEqual(error.exception.code, 2)

    def test_bad_archives(self):
        good = archive()
        lines = good.splitlines(keepends=True)
        for bad in (
            "".join(lines[:-1]),
            "".join(lines[:1] + [lines[2], lines[1]] + lines[3:]),
            good.replace("1,before,before,Transfer,0,2,2,2",
                         "1,before,before,Transfer,0,2,nan,2", 1),
            good.replace("2,after,after,", "2,before,after,", 1),
            good.replace("1,before,before,Transfer,0,2,2,2",
                         "1,before,before,Transfer,0,2,2,2,extra", 1),
        ):
            with self.subTest(prefix=bad[:90]), self.assertRaises(ValueError):
                compare.load(io.StringIO(bad))

    def test_capture_and_exclusive_output(self):
        result = subprocess.CompletedProcess([], 0, stdout=fixture())
        with tempfile.TemporaryDirectory() as tmp, patch.object(
                compare.subprocess, "run", return_value=result) as run:
            path = Path(tmp) / "pairs.csv.gz"
            compare.capture(path, ("before", "after"), 2, 123)
            self.assertEqual(run.call_count, 4)
            commands = [Path(call.args[0][0]).name for call in run.call_args_list]
            self.assertEqual(set(commands[:2]), set(compare.SIDES))
            self.assertEqual(commands[2:], commands[:2][::-1])
            self.assertEqual(run.call_args.args[0][1:], list(compare.COMMAND))
            with compare.series(path, "rt") as stream:
                self.assertEqual(compare.load(stream)[1], 2)
            with self.assertRaises(FileExistsError):
                compare.capture(path, ("before", "after"), 2, 123)

    def test_recovery_capture_and_reference(self):
        result = subprocess.CompletedProcess([], 0, stdout=fixture(recovery=True))
        with tempfile.TemporaryDirectory() as tmp, patch.object(
                compare.subprocess, "run", return_value=result) as run:
            path = Path(tmp) / "pairs.csv"
            ref = Path(tmp) / "reference.csv"
            ref.write_text(result.stdout)
            compare.capture(path, ("before", "after"), 2, 123, ref, recovery=True)
            self.assertEqual(run.call_args.args[0][1:], list(compare.RECOVERY_COMMAND))
            with compare.series(path, "rt") as stream:
                self.assertEqual(compare.load(stream, recovery=True)[1], 2)
            with self.assertRaises(ValueError):
                compare.capture(Path(tmp) / "wrong.csv", ("before", "after"), 2, 123, ref)

    def test_publication_uses_the_same_reference_and_window(self):
        for recovery, test in [(False, "fleet_publication"), (True, "fleet_recovery_publication")]:
            result = subprocess.CompletedProcess([], 0, stdout=fixture(recovery=recovery))
            with self.subTest(recovery=recovery), tempfile.TemporaryDirectory() as tmp, patch.object(
                    compare.subprocess, "run", return_value=result) as run:
                path = Path(tmp) / "pairs.csv"
                ref = Path(tmp) / "reference.csv"
                ref.write_text(result.stdout)
                compare.capture(path, compare.SIDES, 2, 123, ref, recovery=recovery, publication=True)
                self.assertEqual(run.call_count, 4)
                for call in run.call_args_list:
                    self.assertEqual(call.args[0][-2:], ["--exact", "flight::fleet::workload::" + test])
                with compare.series(path, "rt") as stream:
                    self.assertEqual(compare.load(stream, recovery=recovery)[1], 2)

    def test_writer_capture_and_recovery_report(self):
        result = subprocess.CompletedProcess([], 0, stdout=fixture(recovery=True))
        with tempfile.TemporaryDirectory() as tmp, patch.object(
                compare.subprocess, "run", return_value=result) as run:
            path = Path(tmp) / "writer.csv.gz"
            ref = Path(tmp) / "reference.csv"
            ref.write_text(result.stdout)
            base_args = ["fleet_compare.py", str(path), "--writer", "--budget"]
            capture_args = ["--compare", *compare.SIDES, "--pairs", "2", "--reference", str(ref)]
            with patch("sys.argv", [*base_args, *capture_args]), patch(
                    "sys.stdout", new_callable=io.StringIO) as captured:
                self.assertEqual(compare.main(), 0)
            self.assertEqual(run.call_count, 4)
            for call in run.call_args_list:
                self.assertEqual(call.args[0][1:], ["--ignored", "--nocapture", "--exact",
                                                   "flight::fleet::workload::fleet_writer_recovery"])
            with patch("sys.argv", base_args), patch("sys.stdout", new_callable=io.StringIO) as report:
                self.assertEqual(compare.main(), 0)
            self.assertEqual(run.call_count, 4)
            self.assertEqual(captured.getvalue(), report.getvalue())
            rows = list(csv.DictReader(io.StringIO(report.getvalue())))
            self.assertEqual(len(rows), 8)
            self.assertEqual({row["warm_frames"] for row in rows}, {"238"})

    def test_writer_excludes_other_modes(self):
        for option in ("recovery", "publication", "warp"):
            args = ["fleet_compare.py", "unused", "--writer", "--" + option]
            with self.subTest(option=option), patch("sys.argv", args):
                with self.assertRaises(SystemExit) as error:
                    compare.main()
                self.assertEqual(error.exception.code, 2)
                with self.assertRaisesRegex(ValueError, "--writer excludes"):
                    compare.capture(Path("unused"), compare.SIDES, 2, 1, writer=True,
                                    **{option: True})

    def test_capture_rejects_digest_and_work(self):
        good = fixture()
        changed_digest = good.replace("0123456789abcdef", "1123456789abcdef", 1)
        changed_work = good.replace(",0,0,0123456789abcdef", ",1,0,0123456789abcdef", 1)
        for changed in (changed_digest, changed_work):
            results = [subprocess.CompletedProcess([], 0, stdout=s) for s in (good, changed)]
            with tempfile.TemporaryDirectory() as tmp, patch.object(
                    compare.subprocess, "run", side_effect=results):
                with self.assertRaisesRegex(ValueError, "differs"):
                    compare.capture(Path(tmp) / "bad.csv.gz", ("a", "b"), 2, 1)

    def test_separate_models_still_match_each_reference_and_contact_history(self):
        original = fixture()
        changed = original.replace(",0,0,0123456789abcdef", ",1,2,1123456789abcdef")
        logs = {"before": original, "after": changed}

        def execute(command, **kwargs):
            return subprocess.CompletedProcess(command, 0, stdout=logs[Path(command[0]).name])

        with tempfile.TemporaryDirectory() as tmp, patch.object(
                compare.subprocess, "run", side_effect=execute):
            before = Path(tmp) / "original.log"
            after = Path(tmp) / "changed.log"
            before.write_text(original)
            after.write_text(changed)
            path = Path(tmp) / "pairs.csv"
            with self.assertRaisesRegex(ValueError, "requires --reference"):
                compare.capture(path, compare.SIDES, 2, 1, after_reference=after)
            compare.capture(path, compare.SIDES, 2, 1, before, after_reference=after)
            logs["after"] = original
            with self.assertRaisesRegex(ValueError, "after: .*trials differs"):
                compare.capture(Path(tmp) / "drift.csv", compare.SIDES, 2, 1, before,
                                after_reference=after)
            after.write_text(fixture(approach=115))
            with self.assertRaisesRegex(ValueError, "reference mismatch: .*starts differs"):
                compare.capture(Path(tmp) / "shift.csv", compare.SIDES, 2, 1, before,
                                after_reference=after)

    def test_external_reference_checks_first_process(self):
        result = subprocess.CompletedProcess([], 0, stdout=fixture())
        with tempfile.TemporaryDirectory() as tmp, patch.object(
                compare.subprocess, "run", return_value=result) as run:
            ref = Path(tmp) / "reference.csv"
            ref.write_text(fixture().replace("0123456789abcdef", "1123456789abcdef", 1))
            with self.assertRaisesRegex(ValueError, "pair 1 .*Transfer/0/1: digest differs"):
                compare.capture(Path(tmp) / "bad.csv", ("a", "b"), 2, 1, ref)
            self.assertEqual(run.call_count, 1)

    def test_pair_count(self):
        for pairs in (0, -2, 1, 3):
            with self.assertRaises(ValueError):
                compare.capture("unused", ("a", "b"), pairs, 0)


if __name__ == "__main__":
    unittest.main()
