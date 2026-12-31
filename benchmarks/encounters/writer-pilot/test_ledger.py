"""Synthetic read and publication times, in ns."""
import unittest
from unittest.mock import patch

from ledger import account, audit, check_events, offset
import test_drift


class Delivery(unittest.TestCase):
    def test_loss_and_shift_are_separate(self):
        run = {"final": offset(1) + 1000, "drift": 1005, "sim_loss": 5}
        final = {"steps": 1, "shift": 400, "published": run["final"] - 200, "read": run["final"]}
        self.assertEqual(account(run, [{"epoch": 100}, final]),
                         dict(resume=100, shift=400, residual=300, delivery=200, loss=5))
        with self.assertRaises(ValueError):
            account(dict(run, drift=1000), [{"epoch": 100}, final])

    def test_racing_read_keeps_signed_delivery(self):
        run = {"final": offset(1) + 1000, "drift": 1000, "sim_loss": 0}
        final = {"steps": 1, "shift": 0, "published": run["final"] + 20, "read": run["final"]}
        self.assertEqual(account(run, [{"epoch": 300}, final])["delivery"], -20)

    def test_audit_frozen_input_fixture(self):
        # Reuse the original two-tick synthetic fixture, including an
        # overwritten command acknowledgement, without changing the reducer.
        frozen = test_drift.reduce
        results = []

        def reduce_with_audit(raw, control, out, *args):
            run = frozen(raw, control, out, *args)
            results.append((audit(out, run), check_events(out, raw, control)))
            return run

        with patch.object(test_drift, "reduce", reduce_with_audit):
            test_drift.Drift("test_input_run").test_input_run()
        (timing, events), = results
        self.assertEqual(timing["overwrites"], 1)
        self.assertEqual(timing["tail_tick"], 1_000_000)
        self.assertEqual(events["seen"], 1)
        self.assertEqual(events["delayed"], 0)


if __name__ == "__main__":
    unittest.main()
