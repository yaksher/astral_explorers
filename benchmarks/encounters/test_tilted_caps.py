"""Offline tests for paired tilted-cap contact reports."""
import csv
import gzip
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import tilted_caps as caps


def run_rows(side, pair):
    steps, scale = (4, pair) if side == "before" else (6, 2)
    samples = " ".join(str(scale * i) for i in range(101, 0, -1))
    for offset in caps.OFFSETS:
        yield ["cap", str(offset), str(steps), str(steps + offset), "1.25", "-0.5", "0.25", samples]


def archive(firsts=("before", "after")):
    yield list(caps.HEADER)
    for pair, first in enumerate(firsts, 1):
        for side in caps.order(first):
            for row in run_rows(side, pair):
                yield [str(pair), first, side, *row]


def load(rows, pairs=2):
    stream = io.StringIO()
    csv.writer(stream).writerows(rows)
    stream.seek(0)
    return caps.load(stream, pairs)


class TiltedCapsReport(unittest.TestCase):
    def test_report_uses_process_percentiles_and_paired_deltas(self):
        runs, physical = load(archive())
        out = io.StringIO()
        caps.report(runs, physical, 2, out)
        rows = list(csv.DictReader(io.StringIO(out.getvalue())))
        self.assertEqual(len(rows), 21)
        p95 = rows[1]
        self.assertEqual((p95["offset_mm"], p95["stat"]), ("0", "p95"))
        self.assertEqual((p95["before_steps"], p95["after_steps"]), ("4", "6"))
        self.assertEqual((p95["before_ns"], p95["after_ns"]), ("144.0", "192.0"))
        self.assertEqual((p95["paired_change_pct"], p95["ci_low_pct"], p95["ci_high_pct"]),
                         ("+50.00", "+0.00", "+100.00"))

    def test_archive_rejects_missing_cases_and_bad_pair_order(self):
        rows = list(archive())
        for broken in (rows[:-1], rows + rows[-1:], rows[:1] + [rows[2], rows[1]] + rows[3:],
                       list(archive(("before", "before")))):
            with self.assertRaises(ValueError):
                load(broken)
        with self.assertRaisesRegex(ValueError, "even"):
            load(rows, pairs=3)

    def test_archive_rejects_nonfinite_drift_and_bad_samples(self):
        for field, value, message in (
            (5, "0", "invalid physical metrics"),
            (6, "nan", "invalid physical metrics"),
            (7, "2", "physical metrics changed"),
            (8, "0.5", "invalid physical metrics"),
            (9, "-1", "invalid physical metrics"),
            (10, "5 " * 100, "101 positive timing samples"),
            (10, "0 " + "5 " * 100, "101 positive timing samples"),
        ):
            with self.subTest(field=field, message=message), self.assertRaisesRegex(ValueError, message):
                rows = list(archive())
                rows[-1][field] = value
                load(rows)

    def test_capture_is_exclusive_and_strips_astral_environment(self):
        def execute(command, **kwargs):
            rows = run_rows(command[0].name, 1)
            stderr = "\n".join(",".join(row) for row in rows)
            self.assertEqual(kwargs["env"], {"PATH": "/example"})
            return subprocess.CompletedProcess(command, 0, stdout="", stderr=stderr)

        with tempfile.TemporaryDirectory() as temp, patch.dict(
                caps.os.environ, {"ASTRAL_PROFILE": "1", "PATH": "/example"}, clear=True), patch.object(
                caps.subprocess, "run", side_effect=execute) as run:
            before, after, path = (Path(temp) / name for name in ("before", "after", "pairs.csv.gz"))
            before.write_bytes(b"old")
            after.write_bytes(b"new")
            with self.assertRaisesRegex(ValueError, "identical"):
                caps.collect(path, (before, before), 2)
            caps.collect(path, (before, after), 2)
            with self.assertRaises(FileExistsError):
                caps.collect(path, (before, after), 2)
            commands = [call.args[0] for call in run.call_args_list]
            self.assertEqual(len(commands), 4)
            self.assertEqual(commands[:2], list(reversed(commands[2:])))
            for command in commands:
                self.assertEqual(command[1:], list(caps.COMMAND))
            with gzip.open(path, "rt", newline="") as stream:
                self.assertEqual(len(caps.load(stream, 2)[0]), 28)
                stream.seek(0)
                reader = csv.DictReader(stream)
                row = next(reader)
                self.assertEqual(row["samples_ns"], next(run_rows(row["side"], 1))[-1])


if __name__ == "__main__":
    unittest.main()
