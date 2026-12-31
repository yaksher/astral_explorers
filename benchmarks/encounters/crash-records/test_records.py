"""Offline acceptance and negative checks. All service times below are synthetic."""
import csv
import io
import unittest
from unittest.mock import patch

import records
from pacing import replay


class Stock(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.stock = records.stock()

    def test_counter_table_and_clock(self):
        self.assertEqual(sum(map(len, self.stock.values())), 2329)
        table = {(r["case"], r["counter"]): r for r in records.read(records.HERE / "work.csv")}
        for case, rows in self.stock.items():
            for k in records.COUNTS:
                if rows[0][k] != "":
                    r = table.pop((case, k))
                    for name, value in records.stats(rows, k).items():
                        self.assertEqual(r[name], str(value))
            for prev, nxt in zip(rows, rows[1:]):
                self.assertEqual(prev["end_s"], nxt["start_s"])
        self.assertFalse(table)

    def test_short_steps_and_ordered_writer_batches(self):
        for case, cut, count in (("500", 20, 1594), ("250", 39, 466), ("fly", 632, 316)):
            rows = self.stock[case]
            self.assertEqual([i for i, r in enumerate(rows)
                              if float(r["end_s"]) - float(r["start_s"]) < 1/60 - 1e-10], [cut])
            hits = 0
            for r in rows:
                hits += int(r["starts"])
                self.assertEqual(hits, int(r["hits"]))
                self.assertEqual((r["reversals"], r["limited"]), ("0", "false"))
                if int(r["starts"]):
                    self.assertLessEqual(float(r["start_s"]), float(r["first_s"]))
                    self.assertLessEqual(float(r["first_s"]), float(r["last_s"]))
                    self.assertLessEqual(float(r["last_s"]), float(r["end_s"]))
            self.assertEqual(hits, count)

    def test_hidden_start_order_and_counter_difference(self):
        old = self.stock["500"]
        trial = [dict(r) for r in old]
        trial[32].update(trials="176", state="0000000000000000")
        trial[33]["starts_hash"] = "1111111111111111"
        delta = records.differences(old, trial)
        self.assertEqual(set(delta), {"trials", "state", "starts_hash"})
        self.assertEqual(delta["starts_hash"][0], "33")
        with self.assertRaises(ValueError):
            records.differences(old, trial[:-1])

    def test_missing_step_limit_and_false_epoch_fail_closed(self):
        def steps():
            return [dict((k, r[k]) for k in records.STEPS.split(",") if k in r)
                    | dict(step=r["tick"], digest=r["state"], coupled=r["coupled_steps"], wall_ns="")
                    for r in self.stock["pair-warp"]]

        for change in ({"step": "8"}, {"limited": "true"}, {"end_s": "0"},
                       {"start_s": "nan"}, {"wall_ns": "1"}, {"requested_s": "1"}):
            rows = steps()
            rows[0].update(change)
            with patch.object(records, "read", return_value=rows), self.assertRaises(ValueError):
                records.load(records.HERE, "pair-warp")

    def test_free_contact_and_recovery_clocks_are_distinct(self):
        rows = records.read(records.HERE / "contacts.csv")
        self.assertEqual(len(rows), 22)
        self.assertEqual(sum(not r["response_s"] for r in rows), 3)
        self.assertEqual(sum(r["sample_2"] == "open" for r in rows), 2)
        self.assertEqual(sum(bool(r["conditional_gap_2_m"]) for r in rows), 17)
        for r in rows:
            if not r["response_s"]:
                continue
            for i in (1, 2):
                target = float(r["free_hi_s"]) + i/60
                self.assertEqual(float(r[f"deadline_{i}_s"]), target)
                self.assertGreaterEqual(float(r[f"publication_{i}_s"]), target)
        opposed = next(r for r in rows if r["case"] == "pair-opposed")
        self.assertGreater(float(opposed["peak_hi_m"]), float(opposed["publication_peak_hi_m"]))


def services(durations):
    return [dict(tick=i, slice=j, elapsed_ns=ms*1_000_000,
                 committed=str(j == len(parts)-1).lower(), epoch_s=i + int(j == len(parts)-1))
            for i, parts in enumerate(durations) for j, ms in enumerate(parts)]


class Pacing(unittest.TestCase):
    def test_smaller_slices_can_hide_worse_cadence(self):
        a = replay(services([[12], [2], [2]]), [0, 1, 2, 3], False)
        output = io.StringIO()
        b = replay(services([[4, 4, 4], [2], [2]]), [0, 1, 2, 3], True, csv.writer(output))
        self.assertEqual(a["busy_ms"], b["busy_ms"])
        self.assertEqual((a["service_ms"]["max"], b["service_ms"]["max"]), (12, 4))
        self.assertEqual((a["repeated_views"], b["repeated_views"], b["unseen_commits"]), (0, 1, 1))
        self.assertAlmostEqual(b["dispatch_wait_ms"]["max"], 1000/120)
        self.assertAlmostEqual(b["input_to_view_proxy_ms"]["max"], 1000/30)
        self.assertEqual((b["peak_debt_calls"], b["longest_debt_frames"], b["drain_frames"]), (1, 1, 0))
        views = list(csv.DictReader(output.getvalue().splitlines()))
        self.assertEqual([v["visible_tick"] for v in views], ["-1", "1", "2"])
        self.assertEqual([v["sim_debt_s"] for v in views], ["1", "0", "0"])
        self.assertEqual((b["hitches"][0]["read"], b["hitches"][0]["tick"]), (2, 1))

    def test_publish_before_read_at_exact_tie_and_debt_drains(self):
        single = replay(services([[50]]), [0, 1], False)
        self.assertEqual(single["final_view_ms"], 50)
        self.assertEqual(single["max_consecutive_repeats"], 2)
        self.assertEqual(single["drain_frames"], 2)
        queued = replay(services([[50], [1], [1]]), [0, 1, 2, 3], True)
        self.assertEqual(queued["late_frames"], 3)
        self.assertEqual(queued["peak_debt_calls"], 2)
        self.assertEqual(queued["distinct_views"] + queued["unseen_commits"], 3)

    def test_overshoot_skips_occupied_slot(self):
        r = replay(services([[9, 1]]), [0, 1], True)
        self.assertEqual(r["busy_ms"], 10)
        self.assertEqual(r["over_8_ms"], 1)
        self.assertAlmostEqual(r["completed_ms"], 1000/60 + 1)

    def test_no_partial_advances_skipped_ticks_or_missing_commits(self):
        for change in ({"epoch_s": .1}, {"tick": 1}, {"slice": 1},
                       {"committed": "true"}, {"elapsed_ns": 0}):
            rows = services([[1, 1]])
            rows[0].update(change)
            with self.assertRaises(ValueError):
                replay(rows, [0, 1], True)
        with self.assertRaises(ValueError):
            replay(services([[1, 1]])[:1], [0, 1], True)
        with self.assertRaises(ValueError):
            replay(services([[1, 1]]), [0, 1], False)


if __name__ == "__main__":
    unittest.main()
