"""Offline checks for drag-pass collection and archive reporting."""
import csv
import gzip
import io
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import drag_pass as drag


def run_rows(side, block, suite=drag.DRAG):
    scale = 4 if side == "before" else block + 1
    samples = " ".join(str(scale * n) for n in range(101, 0, -1))
    for case in suite.cases:
        yield [*map(str, case), str(scale if side == "before" else 2),
               "2", "-1", "0.0", samples]


def archive(firsts=("before", "after", "after", "before") * 2, suite=drag.DRAG):
    yield list(suite.header)
    for pair, first in enumerate(firsts, 1):
        block = 1 + (pair - 1) // 4
        sides = drag.SIDES if first == "before" else drag.SIDES[::-1]
        for side in sides:
            for row in run_rows(side, block, suite):
                yield [str(block), str(pair), first, side, *row]


def load(rows, pairs=None, suite=drag.DRAG):
    stream = io.StringIO()
    csv.writer(stream).writerows(rows)
    stream.seek(0)
    return drag.load(stream, pairs, suite)


class DragPassTest(unittest.TestCase):
    def test_report_uses_process_percentiles_and_whole_blocks(self):
        results = load(archive(), 8)
        out = io.StringIO()
        drag.report(results, out)
        rows = list(csv.DictReader(io.StringIO(out.getvalue())))
        self.assertEqual(len(rows), 20)
        p95, p99 = rows[:2]
        self.assertEqual((p95["before_ns"], p95["after_ns"]), ("384.0", "240.0"))
        self.assertEqual((p99["before_ns"], p99["after_ns"]), ("400.0", "250.0"))
        self.assertEqual((p95["paired_change_pct"], p95["ci95_low_pct"], p95["ci95_high_pct"]),
                         ("-37.50", "-50.00", "-25.00"))

    def test_requires_complete_balanced_ordered_blocks(self):
        rows = list(archive())
        bad_archives = (rows[:1], rows[:-1], rows + rows[-1:],
                        rows[:1] + [rows[2], rows[1]] + rows[3:],
                        list(archive(("before",) * 4 + ("after",) * 4)))
        for broken in bad_archives:
            with self.assertRaises(ValueError):
                load(broken)
        with self.assertRaisesRegex(ValueError, "expected 12 pairs"):
            load(rows, 12)

    def test_rejects_bad_physics_and_timing_samples(self):
        for field, value, message in (
            (6, "3", "physical observations changed"),
            (8, "-2", "invalid physical observations"),
            (9, "inf", "invalid physical observations"),
            (10, "4 " * 100, "101 positive timing samples"),
            (10, "0 " + "4 " * 100, "101 positive timing samples"),
        ):
            with self.subTest(field=field, message=message), self.assertRaisesRegex(ValueError, message):
                rows = list(archive())
                rows[-1][field] = value
                load(rows)

    def test_collection_archives_validated_rows_and_strips_astral(self):
        for suite, command in ((drag.DRAG, "drag_pass_timing"), (drag.OBLIQUE, "oblique_pass_timing"),
                               (drag.FAST, "fast_pass_timing")):
            with self.subTest(suite=suite.prefix):
                self.check_collection(suite, command)

    def check_collection(self, suite, test_filter):
        def execute(command, **kwargs):
            self.assertEqual(command[1:], [test_filter, "--ignored", "--nocapture", "--test-threads=1"])
            self.assertEqual(kwargs["env"], {"PATH": "/test"})
            stderr = "\n".join(",".join([suite.prefix, *row]) for row in run_rows(command[0].name, 1, suite))
            return subprocess.CompletedProcess(command, 0, stdout="ignored", stderr="noise\n" + stderr)

        with TemporaryDirectory() as temp, patch.dict(
                drag.os.environ, {"ASTRAL_LOG": "1", "PATH": "/test"}, clear=True), patch.object(
                drag.subprocess, "run", side_effect=execute) as run:
            before, after, path = (Path(temp) / name for name in ("before", "after", "pairs.csv.gz"))
            before.write_bytes(b"old")
            after.write_bytes(b"old")
            with self.assertRaisesRegex(ValueError, "identical"):
                drag.collect((before, after), path, 4, suite)
            after.write_bytes(b"new")
            results = drag.collect((before, after), path, 4, suite)
            with gzip.open(path, "rt", encoding="utf-8", newline="") as stream:
                self.assertEqual(drag.load(stream, 4, suite), results)
            with self.assertRaises(FileExistsError):
                drag.collect((before, after), path, 4, suite)
            self.assertEqual(run.call_count, 8)

    def test_oblique_report_and_archive_require_cross_speed(self):
        records = list(archive(suite=drag.OBLIQUE))
        results = load(records, 8, drag.OBLIQUE)
        self.assertEqual(list(results), [(100, 1, 4), (100, 1, -4), (300, 4, 4), (300, 4, -4),
                                        (500, 8, 4), (500, 8, -4), (1000, 16, 4), (1000, 16, -4),
                                        (1800, 30, 4), (1800, 30, -4)])
        out = io.StringIO()
        drag.report(results, out, drag.OBLIQUE)
        rows = list(csv.DictReader(io.StringIO(out.getvalue())))
        self.assertEqual(len(rows), 20)
        self.assertEqual((rows[-1]["speed"], rows[-1]["cross"], rows[-1]["depth"]), ("1800", "30", "-4"))
        with self.assertRaisesRegex(ValueError, "unexpected drag archive header"):
            load(records)
        with self.assertRaisesRegex(ValueError, "unexpected oblique archive header"):
            load(archive(), 8, drag.OBLIQUE)
        records[1][5] = "4"
        with self.assertRaisesRegex(ValueError, "out-of-order oblique row"):
            load(records, 8, drag.OBLIQUE)

    def test_fast_report_and_archive_require_closing_speed(self):
        records = list(archive(suite=drag.FAST))
        results = load(records, 8, drag.FAST)
        self.assertEqual(list(results), [(3000, 20, 4), (3000, 20, -4), (4000, 18, 4), (4000, 18, -4),
                                        (4000, 34, 4), (4000, 34, -4), (4000, 88, 4), (4000, 88, -4)])
        out = io.StringIO()
        drag.report(results, out, drag.FAST)
        rows = list(csv.DictReader(io.StringIO(out.getvalue())))
        self.assertEqual(len(rows), 16)
        self.assertEqual((rows[-1]["speed"], rows[-1]["closing"], rows[-1]["depth"]), ("4000", "88", "-4"))
        for other in (drag.DRAG, drag.OBLIQUE):
            with self.subTest(suite=other.prefix):
                with self.assertRaisesRegex(ValueError, "unexpected fast archive header"):
                    load(archive(suite=other), 8, drag.FAST)
                with self.assertRaisesRegex(ValueError, f"unexpected {other.prefix} archive header"):
                    load(records, 8, other)
        with self.assertRaisesRegex(ValueError, "missing or out-of-order fast row"):
            load(records[:-1], 8, drag.FAST)
        records[1][5] = "18"
        with self.assertRaisesRegex(ValueError, "missing or out-of-order fast row"):
            load(records, 8, drag.FAST)

    def test_cli_rejects_mixed_modes(self):
        with patch("sys.argv", ["drag_pass.py", "unused.csv.gz", "--oblique", "--fast"]), patch(
                "sys.stderr", new_callable=io.StringIO) as stderr:
            with self.assertRaises(SystemExit) as error:
                drag.main()
            self.assertEqual(error.exception.code, 2)
            self.assertIn("not allowed with argument --oblique", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
