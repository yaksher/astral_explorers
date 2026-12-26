import csv
import gzip
import io
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from burst import HEADER, difference, load, read, recovery, summarize


def fixture():
    out = io.StringIO()
    out.write("running 1 test\n")
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(HEADER)
    for frame in range(1, 121):
        released = 4 if frame >= 95 else 0
        writer.writerow((frame, 2 * frame, frame, 1000,
                         2000 - released, released, int(frame == 103), int(frame >= 103),
                         2, 364, {6: 30, 95: 31}.get(frame, 29),
                         int(frame < 6) + int(frame < 95), int(frame == 95),
                         "0123456789abcdef"))
    out.write("\ntest burst_workload ... ok\ntest result: ok. 1 passed\n")
    return out.getvalue()


def edit(row_number, **fields):
    lines = fixture().splitlines()
    index = lines.index(",".join(HEADER)) + row_number
    values = next(csv.reader([lines[index]]))
    for key, value in fields.items():
        values[HEADER.index(key)] = str(value)
    lines[index] = ",".join(values)
    return "\n".join(lines)


class BurstTest(unittest.TestCase):
    def cli(self, *paths, optimized=False):
        script = Path(__file__).with_name("burst.py")
        flags = ["-B", "-O"] if optimized else ["-B"]
        return subprocess.run([sys.executable, *flags, str(script), *map(str, paths)],
                              capture_output=True, text=True, check=False)

    def test_cli_compares_runs_and_rejects_differences(self):
        with tempfile.TemporaryDirectory() as directory:
            first = Path(directory) / "first.csv"
            second = Path(directory) / "second.csv.gz"
            first.write_text(fixture(), encoding="utf-8")
            with gzip.open(second, "wt", encoding="utf-8") as stream:
                stream.write(edit(1, cpu_us=999, wall_us=2000))
            for optimized in (False, True):
                result = self.cli(first, second, optimized=optimized)
                self.assertEqual(result.returncode, 0, result.stderr)
                metrics = {row["metric"]: row for row in csv.DictReader(io.StringIO(result.stdout))}
                self.assertEqual(metrics["worst_cpu_us"]["frames"], "1")
                self.assertIn("60hz_recovery_sim_ms", metrics)
            with gzip.open(second, "wt", encoding="utf-8") as stream:
                stream.write(edit(4, digest="fedcba9876543210"))
            result = self.cli(first, second, optimized=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("digest", result.stderr)

    def test_cli_rejects_invalid_and_failed_logs_optimized(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "input.csv"
            for content in (edit(1, cpu_us="nan"),
                            fixture().replace("test result: ok.", "test result: FAILED."),
                            fixture().split("120,240,")[0]):
                path.write_text(content, encoding="utf-8")
                result = self.cli(path, optimized=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertTrue(result.stderr)

    def test_summary_and_comparison(self):
        a = load(io.StringIO(fixture()))
        b = load(io.StringIO(edit(1, cpu_us=999)))
        self.assertIsNone(difference(a, b))
        self.assertEqual(recovery(a, 5000), (0., 0., 95))
        out = io.StringIO()
        summarize(a, out)
        self.assertIn("worst_cpu_us,120.000,120", out.getvalue())
        self.assertIn("60hz_recovery_sim_ms,0.000,95", out.getvalue())
        b[3]["digest"] = "fedcba9876543210"
        self.assertIn("frame 4: digest differs", difference(a, b))

    def test_recovery_pays_down_work_and_requires_five_clear_frames(self):
        rows = load(io.StringIO(fixture()))
        rows[93]["wall_us"] = 17000
        self.assertEqual(recovery(rows, 5000), (12000., 0., 97))
        rows[114]["wall_us"] = 6000
        self.assertEqual(recovery(rows, 5000), (12000., 0., 116))
        rows[115]["wall_us"] = 9000
        self.assertEqual(recovery(rows, 5000), (12000., 0., None))
        rows[-1]["wall_us"] = 30000
        self.assertEqual(recovery(rows, 5000), (25000., 25000., None))

    def test_gzip_and_csv(self):
        with tempfile.TemporaryDirectory() as directory:
            plain = Path(directory) / "burst.csv"
            zipped = Path(directory) / "burst.csv.gz"
            plain.write_text(fixture(), encoding="utf-8")
            with gzip.open(zipped, "wt", encoding="utf-8") as stream:
                stream.write(fixture())
            self.assertIsNone(difference(read(plain), read(zipped)))

    def test_invalid_rows(self):
        for bad in (
            edit(1, frame=0), edit(1, tick=3), edit(1, cpu_us="nan"),
            edit(1, wall_us="inf"), edit(1, cpu_us=-1), edit(1, trials="-1"),
            edit(1, digest="0123456789ABCDEF"), edit(1, ship_parts=1999),
            edit(1, ship_parts=1996, released_parts=4),
            edit(95, ship_parts=2000, released_parts=0), edit(95, stage=0),
            edit(95, commands=29), edit(104, hits=0), edit(6, supported=2),
            edit(10, trials=0), edit(103, starts=2), edit(2, starts=1, hits=1),
            fixture().replace("test result: ok.", "test result: FAILED."),
            fixture() + "extra,line\n",
            fixture() + ",".join(HEADER) + "\n",
            fixture().replace(",".join(HEADER), "bad header"),
            fixture().split("120,240,")[0],
        ):
            with self.subTest(bad=bad[:100]), self.assertRaises(ValueError):
                load(io.StringIO(bad))

    def test_required_workload_events(self):
        for key in ("starts", "candidates", "supported"):
            rows = load(io.StringIO(fixture()))
            lines = [",".join(HEADER)]
            for row in rows:
                row[key] = 0
                if key == "starts":
                    row["hits"] = 0
                lines.append(",".join(str(row[k]) for k in HEADER))
            with self.subTest(key=key), self.assertRaises(ValueError):
                load(io.StringIO("\n".join(lines)))


if __name__ == "__main__":
    unittest.main()
