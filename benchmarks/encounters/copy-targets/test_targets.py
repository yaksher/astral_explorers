"""Synthetic retry, parity, rank and denominator checks. No capture is launched."""
from collections import Counter, defaultdict
import csv
import lzma
import unittest
from capture import lanes, matched
from targets import FIELDS, HERE, QUERY, STATE, analyze, collapse, fraction, ranked, sensitivity, windows


def row(tick, trials, stock, pages, call=0):
    r = dict.fromkeys(STATE + ["ter", *QUERY, *FIELDS], "0")
    r.update(tick=str(tick), call=str(call), start=str(tick), request=str(tick + 1),
             end=str(tick + 1), trials=str(trials), stock_edit_requested=str(stock),
             pages_edit_requested=str(pages))
    return r


def sample():
    rows = [row(0, 5, 5, 10), row(1, 5, 80, 5), row(2, 4, 20, 10), row(2, 4, 5, 1, 1)]
    rows[2].update(end="2.5", stock_cut_bytes="80", stock_edit_alloc="2", stock_id_bytes="12")
    rows[3].update(start="2.5", stock_edit_grow="3", stock_bounds_bytes="48")
    return rows + [row(t, 0, 0, 0) for t in range(3, 101)]


class TestTargets(unittest.TestCase):
    def test_portable_groups_against_call_rows(self):
        # Independently select each group from the individual calls using
        # a sorted list of scores. Repeated requests contribute before ranking.
        streams = defaultdict(lambda: defaultdict(Counter))
        sums = ("trials", "casts", *QUERY, *FIELDS)
        with lzma.open(HERE / "calls.csv.xz", "rt") as f:
            for r in csv.DictReader(f):
                entry = streams[r["workers"], r["scenario"]][int(r["tick"])]
                entry.update({k: int(r[k]) for k in sums})
                entry["calls"] += 1
        self.assertEqual(len(streams), 12)
        with lzma.open(HERE / "groups.csv.xz", "rt") as f:
            groups = {(r["workers"], r["scenario"], r["phase"], r["metric"], r["group"]): r
                      for r in csv.DictReader(f)}
        with (HERE / "ranks.csv").open() as f:
            ranks = list(csv.DictReader(f))
        self.assertEqual(len(ranks), 272)
        for r in ranks:
            key = (r["workers"], r["scenario"], r["phase"], r["metric"])
            data = streams[key[:2]]
            ids = range(*windows(key[1])[key[2]])
            score = {i: data[i][key[3]] for i in ids}
            size = (len(ids) - 1) // 100 + 1
            limit = sorted(score.values(), reverse=True)[size - 1]
            strict = {i for i in ids if score[i] > limit}
            tied = [i for i in ids if score[i] == limit]
            top = strict.union(tied[:size-len(strict)])
            inclusive = strict.union(tied)
            self.assertEqual(top, set(map(int, r["ticks"].split())))
            self.assertEqual(int(r["tied"]), len(tied))
            for label, selected in (("top", top), ("rest", set(ids) - top), ("tied", tied),
                                    ("inclusive", inclusive), ("below", set(ids) - inclusive)):
                raw = groups[(*key, label)]
                self.assertEqual(int(raw["targets"]), len(selected))
                for field in ("calls", *sums):
                    self.assertEqual(int(raw[field]), sum(data[i][field] for i in selected))

    def test_retry_precedes_rank_and_growth_is_a_request(self):
        data = collapse(sample())
        self.assertEqual(ranked(data, set(data), "trials"), ([2, 0], {0, 1}, 5))
        self.assertEqual([data[2][k] for k in ("calls", "trials", "stock_requests",
                         "stock_index_bytes", "stock_cut_bytes", "saved")], [2, 8, 5, 60, 80, 14])

    def test_tie_extremes_include_negative_savings(self):
        data = collapse(sample())
        self.assertEqual(sensitivity(data, [2, 0], {0, 1}), (9, 89))
        tables = defaultdict(list)
        analyze(data, "sample", "4", "all", (0, 101), tables)
        result = tables["ranks"][0]
        self.assertEqual((result["saved"], result["rest"], result["inclusive_saved"]), (9, 75, 84))
        self.assertEqual(result["of_phase"], "9/84")
        self.assertEqual(result["of_group"], "9/30")
        self.assertEqual(fraction(0, 0), "")
        # All cast scores tie at zero. Early IDs are deterministic, never evidence of work.
        self.assertEqual(tables["ranks"][1]["inclusive"], 101)
        self.assertTrue(all(r["positive"] == 0 for r in tables["overlap"]))
        self.assertEqual(ranked(data, range(60), "casts"), ([0], set(range(60)), 0))

    def test_reject_bad_call_epoch_and_reordered_target(self):
        for index, key, value in ((3, "call", "2"), (3, "start", "2"), (3, "request", "4"),
                                  (2, "tick", "3"), (3, "tick", "0")):
            rows = sample()
            rows[index][key] = value
            with self.assertRaises(AssertionError):
                collapse(rows)

    def test_compare_every_record_before_collapsing(self):
        data = dict.fromkeys("journal prior substrate sub_prior pushes extensions".split(), "0")
        a = dict(row(0, 1, 7, 4), **data)
        window = dict(a, limited="false", bytes="0")
        matched(a, a.copy(), window)
        for key in (*STATE, "ter", "journal"):
            with self.assertRaises(AssertionError):
                matched(a, dict(a, **{key: "different"}), window)

    def test_last_is_a_subset_not_a_third_lane(self):
        ref = dict(tick="0", call="1")

        def records(values):
            return iter(dict(ref, lane=lane, scopes="0", visits=str(n)) for lane, n in
                        zip(("serial", "workers", "last"), values, strict=True))
        self.assertEqual(lanes(records([3, 7, 6]), ref, "4")["visits"], 10)
        self.assertEqual(lanes(records([3, 0, 0]), ref, "1")["visits"], 3)
        for n, values in (("4", [3, 7, 8]), ("1", [3, 1, 0])):
            with self.assertRaises(AssertionError):
                lanes(records(values), ref, n)


if __name__ == "__main__":
    unittest.main()
