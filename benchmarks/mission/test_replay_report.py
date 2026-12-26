import csv
import io
from pathlib import Path
import unittest

from replay_report import BUILDS, CASES, HEADER, summarize, window_bounds


def fixture():
    rows = [list(HEADER)]
    for pair in (1, 2):
        for build in BUILDS[::1 if pair == 1 else -1]:
            for case in CASES:
                ticks = 12000 if case in ("lune", "first_12000") else 100
                ns = 100 if build == "base" else 80
                rows.append([str(pair), build, case, str(ticks), str(ticks * ns),
                             str(ns), str(ns), str(ns)])
    return rows


def stream(rows):
    result = io.StringIO()
    csv.writer(result).writerows(rows)
    result.seek(0)
    return result


def window_fixture():
    rows = []
    for row in fixture():
        rows.append(row)
        if len(row) == len(HEADER) and row[2] == CASES[-1]:
            ns = 100 if row[1] == "base" else 80
            for name, ticks in (("lune_1_100", 100), ("lune_101_200", 100)):
                rows.append([row[0], row[1], name, str(ticks), str(ticks * ns),
                             str(ns), str(ns), str(ns)])
    return rows


def report(source):
    output = io.StringIO()
    summarize(source, output)
    output.seek(0)
    return list(csv.DictReader(output))


class ReplayReportTests(unittest.TestCase):
    def test_windows(self):
        self.assertEqual(window_bounds("lune_101_200"), (101, 200))
        rows = report(stream(window_fixture()))
        self.assertEqual(len(rows), 32)
        self.assertEqual(rows[-1]["case"], "lune_101_200")
        self.assertEqual(rows[-1]["change_pct"], "-20.0")

    def test_bad_window_names(self):
        for name in ("lune_0_1", "lune_01_2", "lune_3_2", "lune_1_5184001",
                     "lune_1_999999999999999999", "lune_1_2\n", "lune_١_٢"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                window_bounds(name)

    def test_bad_windows(self):
        mutations = [
            lambda r: r[7].__setitem__(2, "lune_101_200"),  # duplicate
            lambda r: r[8].__setitem__(2, "lune_1_100"),  # reversed order
            lambda r: r[7].__setitem__(2, "lune_1_12001"),
            lambda r: r[7].__setitem__(3, "99"),
            lambda r: r[7].__setitem__(4, "1200001"),
            lambda r: r[15].__setitem__(2, "lune_2_101"),  # other build differs
            lambda r: r.pop(7),
        ]
        for mutate in mutations:
            with self.subTest(mutation=mutate):
                rows = window_fixture()
                mutate(rows)
                with self.assertRaises(ValueError):
                    report(stream(rows))

    def test_synthetic_pairs(self):
        rows = report(stream(fixture()))
        self.assertEqual(len(rows), 24)
        self.assertEqual(rows[0], dict(case="lune", metric="ns_per_tick", pairs="2",
                                       base="100.000", candidate="80.000", change_pct="-20.0",
                                       low95_pct="-20.0", high95_pct="-20.0"))

    def test_historical_report(self):
        path = Path(__file__).resolve().parents[1] / "lan" / "solo-replay.csv"
        with path.open(newline="") as source:
            rows = report(source)
        self.assertEqual(len(rows), 24)
        by_metric = {(r["case"], r["metric"]): r for r in rows}
        for key, expected in [(("lune", "ns_per_tick"), ("-6.0", "-18.5", "+0.3")),
                              (("first_12000", "ns_per_tick"), ("-1.3", "-11.9", "+3.7"))]:
            row = by_metric[key]
            self.assertEqual(row["pairs"], "30")
            self.assertEqual(tuple(row[k] for k in ("change_pct", "low95_pct", "high95_pct")), expected)

    def test_reject_bad_records(self):
        mutations = [
            lambda r: r[0].__setitem__(0, "block"),
            lambda r: r.pop(),
            lambda r: r[2].__setitem__(2, "lune"),
            lambda r: r[1].__setitem__(3, "11999"),
            lambda r: r[1].__setitem__(3, "5184001"),
            lambda r: r[2].__setitem__(3, "11999"),
            lambda r: r[2].__setitem__(4, "1200001"),
            lambda r: r[3].__setitem__(3, "0"),
            lambda r: r[1].__setitem__(4, "nan"),
            lambda r: r[1].__setitem__(5, "101"),
            lambda r: r[1].__setitem__(4, "1"),
            lambda r: r[1].append("extra"),
            lambda r: r.__setitem__(slice(13, 25), [row[:1] + row[1:] for row in r[1:13]]),
        ]
        for mutate in mutations:
            with self.subTest(mutation=mutate):
                rows = fixture()
                mutate(rows)
                with self.assertRaises(ValueError):
                    report(stream(rows))

    def test_reject_unbalanced_order(self):
        rows = fixture()
        rows[13:25] = [["2", *row[1:]] for row in rows[1:13]]
        with self.assertRaisesRegex(ValueError, "balanced"):
            report(stream(rows))

    def test_coarse_clock_keeps_values_without_a_ratio(self):
        rows = fixture()
        rows[1][5] = "0"
        first = report(stream(rows))[:3]
        self.assertEqual(first[1]["base"], "50.000")
        self.assertEqual(first[1]["change_pct"], "")
        self.assertEqual(first[2]["change_pct"], "-20.0")


if __name__ == "__main__":
    unittest.main()
