"""Synthetic durations only. Exercise alignment, retry charges and peak selection."""
import unittest

from exposure import KEYS, join, mask_bounds, rank


def fixture():
    query, timed = [], []
    for tick in range(1800):
        for call in range(2 if tick == 57 else 1):
            q = {k: "0" for k in KEYS}
            q.update(tick=str(tick), call=str(call), state="1" * 16, visits=20, dense_visits=15,
                     groups=1, avoid=10, serial_avoid=4, last_avoid=2)
            query.append(q)
            t = dict(q, state="0" * 16, step_ns=1, publish_ns=5)
            if tick == 57:
                t["step_ns"] = 10_000_000
            if tick == 59:
                t["step_ns"] = 19_000_000
                t["publish_ns"] = 15_000_000
            timed.append(t)
    timed[-1]["state"] = query[-1]["state"]
    return query, timed


class Alignment(unittest.TestCase):
    def test_sum_retries_then_rank_both_clocks(self):
        query, timed = fixture()
        rows = join(query, timed, True)
        self.assertEqual(rows[57]["step_ns"], 20_000_000)
        self.assertEqual(rows[57]["avoid"], 20)
        for clock, expected in [("step", 57), ("combined", 59)]:
            out = {r["group"]: r for r in rank({}, rows, [rows] * 6, clock, 181)}
            self.assertEqual(out["peak_cost"]["slowest_tick"], expected)
            self.assertEqual(out["peak_skip"]["slowest_tick"], 57)
            self.assertEqual(out["all"]["samples_over_60hz"], 12)
            self.assertEqual(out["all"]["samples_over_30hz"], 6 if clock == "combined" else 0)
            self.assertEqual(out["slowest_1pct"]["count"], 2)
            self.assertEqual(out["all"]["calls"], 182)

    def test_incomplete_groups_and_copies(self):
        for groups in [[], [1, 7], [8, 7, 1], [8, 8, 8], [81, 31, 56]]:
            low, high = mask_bounds(len(groups), sum(groups) * 48)
            actual = sum(n // 8 for n in groups) * 768
            self.assertLessEqual(low, actual)
            self.assertLessEqual(actual, high)

    def test_reject_missing_retry_wrong_work_and_state(self):
        query, timed = fixture()
        for bad in (timed[:58] + timed[59:], [dict(timed[0], trials="1")] + timed[1:],
                    timed[:-1] + [dict(timed[-1], state="0" * 16)]):
            with self.assertRaises((ValueError, AssertionError)):
                join(query, bad, True)


if __name__ == "__main__":
    unittest.main()
