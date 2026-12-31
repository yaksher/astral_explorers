from collections import Counter
import unittest
from reduce import paired, summary
from series import ARMS, CASES, order


class TestPilot(unittest.TestCase):
    def test_window_counts_include_retries(self):
        steps = [1, 2, 3, 4, 5, 6, 7]
        rows = [dict(tick=i, step_ns=v, publish_ns=1) for i, v in enumerate(steps)]
        rows.append(dict(tick=3, step_ns=33_333_328, publish_ns=0))
        data = summary(rows, "step+publish", 2, 5)
        self.assertEqual(data, dict(sum=33_333_343, p95=33_333_333, p99=33_333_333,
                                    peak=33_333_333, tick=3, over60=1, over30=0))

    def test_same_worst_selects_first_in_range(self):
        rows = [dict(tick=i, step_ns=100, publish_ns=20) for i in range(181)]
        self.assertEqual(summary(rows, "step", 60, 181)["tick"], 60)
        self.assertEqual(summary(rows, "publish", 60, 181)["sum"], 2420)

    def test_block_order_and_signs(self):
        schedule = list(order())
        self.assertEqual([row[-1] for row in schedule], list(range(72)))
        raw = {}
        for case in CASES:
            items = [r for r in schedule if r[2] == case]
            self.assertEqual(Counter(r[1] for r in items), dict.fromkeys(range(6), 2))
            self.assertEqual(Counter(r[3] for r in items[::2]), dict.fromkeys(ARMS, 3))
            for i in range(6):
                trial_first = items[i * 2][3] == ARMS[1]
                for arm in ARMS:
                    raw[i, arm, (case, "full", "sum")] = (100 if arm == ARMS[0]
                                                          else 120 if trial_first else 60)
        for r in paired(raw):
            self.assertEqual((r["saving"], r["stock_first"], r["pages_first"]), (10, 40, -20))


if __name__ == "__main__":
    unittest.main()
