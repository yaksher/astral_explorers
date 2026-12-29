"""Small offline checks for the archived comparison. No simulator or timing."""
import csv
import gzip
from pathlib import Path
import tempfile
import unittest

from reduce import check_state, report
from run import ARMS, PRIMARY, cases, records

DATA = Path(__file__).parent / "data"


class Results(unittest.TestCase):
    def test_recompute_all_blocks(self):
        with tempfile.TemporaryDirectory() as folder:
            scratch = Path(folder)
            clock = scratch / "timings.csv.gz"
            clock.write_bytes((DATA / clock.name).read_bytes())
            report(scratch)
            for name in ("blocks.csv", "intervals.csv"):
                self.assertEqual((DATA / name).read_bytes(), (scratch / name).read_bytes())
            rows = gzip.decompress(clock.read_bytes()).splitlines(keepends=True)
            rows[1], rows[2] = rows[2], rows[1]
            clock.write_bytes(gzip.compress(b"".join(rows)))
            with self.assertRaisesRegex(ValueError, "clock order"):
                report(scratch)

    def test_all_step_histories_and_allocation_totals(self):
        with (gzip.open(DATA / "observed.csv.gz", "rt") as obs,
              gzip.open(DATA / "primary.csv.gz", "rt") as plain,
              (DATA / "allocations.csv").open() as counts):
            states, clocks, totals = map(csv.DictReader, (obs, plain, counts))
            # Primary rows are emitted in the first randomized block's case order.
            plain_cases = {name: [] for name in PRIMARY}
            for clock in clocks:
                plain_cases[clock["case"]].append(clock)
            for name, n, hz in cases():
                if name in PRIMARY:
                    self.assertEqual(len(plain_cases[name]), n)
                history = []
                for arm in ARMS:
                    summary = next(totals)
                    self.assertEqual((summary["case"], summary["hz"], summary["arm"],
                                      summary["steps"]), (name, str(hz), arm, str(n)))
                    sums = {k: 0 for k in summary if k.endswith(("_calls", "_bytes"))}
                    for i in range(n):
                        row = next(states)
                        self.assertEqual((row["case"], row["hz"], row.pop("arm"), row["step"]),
                                         (name, str(hz), arm, str(i)))
                        for k in sums:
                            sums[k] += int(row.pop(k))
                        if arm == "stock":
                            history.append(row)
                            if name in PRIMARY:
                                check_state(dict(plain_cases[name][i], step_ms="0"), row, name)
                        else:
                            self.assertEqual(row, history[i])
                    for k, value in sums.items():
                        self.assertEqual(int(summary[k]), value)
                    for k in ("end_s", "hits", "lost", "debris", "edits"):
                        self.assertEqual(summary[k], row[k])
            for stream in (states, totals):
                self.assertIsNone(next(stream, None))

    def test_history_rejects_missing_step_and_different_damage(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "short.csv"
            path.write_text("step,n\n0,20\n2,21\n")
            with self.assertRaisesRegex(ValueError, "incomplete"):
                records(path, 2)
        with gzip.open(DATA / "observed.csv.gz", "rt") as stream:
            observed = next(r for r in csv.DictReader(stream)
                            if r["case"] == "500" and r["step"] == "32")
        with gzip.open(DATA / "primary.csv.gz", "rt") as stream:
            clock = next(r for r in csv.DictReader(stream)
                         if r["case"] == "500" and r["tick"] == "32")
        clock["step_ms"] = "0.0"
        check_state(clock, observed, "500")
        for field in ("trials", "parts_lost", "edits", "hits", "time_s"):
            with self.assertRaisesRegex(ValueError, field):
                check_state(dict(clock, **{field: "-1"}), observed, "500")


if __name__ == "__main__":
    unittest.main()
