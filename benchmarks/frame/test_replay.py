import contextlib
import csv
import gzip
import io
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import compare


class CompareTest(unittest.TestCase):
    def test_ambiguous_workloads_do_not_start_collection(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "a.kfr"
            source.write_bytes(b"record")
            for extra in (["--scene", "flight 45"], ["--replay", str(source)]):
                with self.subTest(extra=extra):
                    series = root / "out.csv.gz"
                    result = subprocess.run(
                        [sys.executable, "-B", "-O", compare.__file__, str(series),
                         "--compare", "before", "after", "--replay", str(source), *extra],
                        capture_output=True, check=False)
                    self.assertEqual(result.returncode, 2, result.stderr)
                    self.assertFalse(series.exists())

    def setup_run(self, root, replay=False):
        work = root / "work"
        work.mkdir()
        path = root / "input.kfr"
        path.write_bytes(b"record")
        args = SimpleNamespace(compare=[Path("before"), Path("after")],
                               scene=None if replay else ["flight 45"],
                               replay=[path] if replay else None,
                               pairs=1, seed=1, frames=2, cpu=True, series=root / "series.gz")
        return args, work

    def runner(self, calls, *, different_png=False, different_record=False,
               missing_png=False, duplicate=False):
        def run(command, **kwargs):
            env = dict(kwargs["env"])
            calls.append((list(command), env))
            build = str(command[0])
            if command[1] == "--capture":
                png = Path(command[2])
                record = Path(env["ASTRAL_EXPLORERS_RECORD_FRAME"])
                record.write_bytes(build.encode() if different_record else b"same record")
            else:
                self.assertEqual(command[1], "--replay-frame")
                self.assertNotIn("ASTRAL_EXPLORERS_RECORD_FRAME", env)
                png = Path(command[3])
            if not missing_png:
                png.write_bytes(build.encode() if different_png else b"same image")
            out = io.StringIO()
            writer = csv.writer(out, lineterminator="\n")
            writer.writerow(["frame", *compare.TIMES, "in_flight", "patches", *compare.CPU])
            for frame in range(2):
                writer.writerow([0 if duplicate else frame, 1, 1, 0, 2, 1, 5, 1, 1])
            return subprocess.CompletedProcess(command, 0, stdout=out.getvalue())
        return run

    def test_capture_and_replay_profiles(self):
        for replay in (False, True):
            with self.subTest(replay=replay), tempfile.TemporaryDirectory() as directory:
                args, work = self.setup_run(Path(directory), replay)
                calls = []
                with patch.object(compare.subprocess, "run", side_effect=self.runner(calls)):
                    with contextlib.redirect_stdout(io.StringIO()):
                        self.assertEqual(compare.collect(args, work), [])
                self.assertEqual(len(calls), 2)
                if replay:
                    for command, _ in calls:
                        self.assertEqual(command[1:3], ["--replay-frame", args.replay[0]])
                else:
                    self.assertTrue(all(command[1] == "--capture" for command, _ in calls))
                with gzip.open(args.series, "rt") as stream:
                    rows = list(csv.DictReader(stream))
                self.assertEqual({r["scene"] for r in rows},
                                 {"input.kfr" if replay else "flight 45"})
                report = io.StringIO()
                with contextlib.redirect_stdout(report):
                    compare.report(args.series)
                self.assertIn("zero baseline", report.getvalue())
                self.assertIn("median paired", report.getvalue())

    def test_mismatch_evidence(self):
        for replay, options in ((False, {"different_png": True}),
                                (True, {"different_png": True})):
            with self.subTest(replay=replay), tempfile.TemporaryDirectory() as directory:
                args, work = self.setup_run(Path(directory), replay)
                with patch.object(compare.subprocess, "run",
                                  side_effect=self.runner([], **options)):
                    with contextlib.redirect_stdout(io.StringIO()):
                        mismatches = compare.collect(args, work)
                self.assertEqual(len(mismatches), 1)
                evidence = Path(mismatches[0])
                self.assertTrue((evidence / "0.png").is_file())
                self.assertTrue((evidence / "1.png").is_file())
                if replay:
                    self.assertEqual((evidence / "input.kfr").read_bytes(), b"record")
                else:
                    self.assertEqual((evidence / "0.kfr").read_bytes(), b"same record")

    def test_capture_rejects_different_records(self):
        with tempfile.TemporaryDirectory() as directory:
            args, work = self.setup_run(Path(directory))
            with patch.object(compare.subprocess, "run",
                              side_effect=self.runner([], different_record=True)):
                with contextlib.redirect_stdout(io.StringIO()), self.assertRaisesRegex(
                        ValueError, "final render records differ"):
                    compare.collect(args, work)

    def test_reject_stale_png_and_duplicate_frames(self):
        for options in ({"missing_png": True}, {"duplicate": True}):
            with self.subTest(options=options), tempfile.TemporaryDirectory() as directory:
                args, work = self.setup_run(Path(directory))
                for build in (0, 1):
                    (work / f"{build}.png").write_bytes(b"stale image")
                with patch.object(compare.subprocess, "run",
                                  side_effect=self.runner([], **options)):
                    with contextlib.redirect_stdout(io.StringIO()), self.assertRaises(ValueError):
                        compare.collect(args, work)


if __name__ == "__main__":
    unittest.main()
