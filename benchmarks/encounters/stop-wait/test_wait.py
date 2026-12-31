"""No live calls. Assertions also run under python -O."""
import unittest

from controls import load
from model import (CHEAP, HALF, LATE, MS, PERIOD, after_tick, feedback, fifo,
                   idle_command, offset, patterns, read, schedule)


class TestWait(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.cases = load()

    def test_deadlines_and_rebase(self):
        self.assertEqual([offset(i) for i in range(4)], [0, 16666667, 33333333, 50000000])
        self.assertEqual((offset(60), HALF), (1000000000, 8333333))
        for tick in (1, 2, 3, 60001):
            epoch = 4 * MS
            for ns in (-1, 0, 1):
                pub = epoch + offset(tick + 1) + ns
                for trial in (False, True):
                    nxt = after_tick(epoch, tick, 0, pub, True, trial)
                    if ns < 0:
                        self.assertEqual(nxt, (epoch, tick + 1, "keep"))
                    else:
                        e, i, reason = nxt
                        self.assertEqual((i, reason), (1, "half" if trial else "full"))
                        self.assertEqual(e + offset(i) - pub, HALF if trial else PERIOD)
                        self.assertEqual(after_tick(e, i, 0, e + offset(i) + CHEAP, True, trial),
                                         (e, 2, "keep"))

    def test_lag_equality_does_not_drop_ordinary_catchup(self):
        for stop in (True, False):
            for ns in (-1, 0, 1):
                lag = 100 * MS + ns
                pub = PERIOD + lag + CHEAP
                expected = "lag" if ns > 0 else ("full" if stop else "keep")
                for trial in (False, True):
                    self.assertEqual(after_tick(0, 1, lag, pub, stop, trial)[2], expected)

    def test_no_stop_stall_and_reset(self):
        ordinary = [c._replace(stop=False) for c in self.cases["500"][:9]]
        costs = [130 * MS] + [CHEAP] * 8
        stock = schedule(ordinary, costs, False)
        self.assertEqual(stock, schedule(ordinary, costs, True))
        self.assertEqual(stock[1].start, stock[0].end)
        self.assertEqual(stock[1].rule, "lag")
        self.assertEqual(stock[2].start, stock[1].end + PERIOD)
        for ns in (0, 1, 450 * MS):
            calls = self.cases["500"][:2]
            run = schedule(calls, [100 * MS + ns, CHEAP], True)
            self.assertEqual(run[1].start, run[0].end + PERIOD)
            wake = schedule(calls, [CHEAP] * 2, True, wake={1: 100 * MS + ns})
            self.assertEqual(wake[0].rule, "full" if ns == 0 else "lag")

    def test_unrelated_stops_and_paused_boundary(self):
        calls = self.cases["500"][:2]
        for kind in ("warp", "at_node", "program", "encounter_limit", "terminal", "unknown"):
            stock = schedule(calls, [LATE, CHEAP], False)
            self.assertEqual(schedule(calls, [LATE, CHEAP], True, causes={1: kind}), stock)
        for trial in (True, False):
            # A pause queued during the busy first tick drains after the exchange.
            run = schedule(calls, [LATE, CHEAP], trial)
            self.assertEqual(fifo(run, [PERIOD + 1]).dispatch, [run[0].end])
            clock = after_tick(0, 1, 0, run[0].end, True, trial)[:2]
            for action in ("pause", "suspend"):
                parked = idle_command(clock, action, run[0].end)
                self.assertIsNone(parked)
                if action == "pause":
                    parked = idle_command(parked, "step", run[0].end + 1)
                    self.assertIsNone(parked)
                self.assertEqual(idle_command(parked, "resume", 95 * MS), (95 * MS, 1))
            for action in ("retire", "terminal"):
                off = idle_command(clock, action, run[0].end)
                self.assertEqual(idle_command(off, "resume", 95 * MS), action)

    def test_pinned_commitments_and_cluster(self):
        for calls in self.cases.values():
            for name, costs in patterns(calls):
                a, b = [schedule(calls, costs, trial) for trial in (False, True)]
                for run in (a, b):
                    self.assertEqual([calls[t.step-1] for t in run], calls)
                    self.assertTrue(all(t.start == t.due for t in run))
                    self.assertTrue(all(u.end < t.start for u, t in zip(run, run[1:])))
                if name == "flat":
                    self.assertEqual(a, b)
                elif name == "cluster":
                    self.assertEqual(a[-1].end - b[-1].end, 50000004)
                    self.assertGreaterEqual(a[-1].end - b[-1].end, PERIOD)

    def test_first_two_parked_calls(self):
        for case, n, m in (("500", 40, 50), ("250", 48, 52)):
            calls = self.cases[case][:2]
            a, b = [schedule(calls, [LATE, CHEAP], trial) for trial in (False, True)]
            self.assertEqual([a[0].end, a[1].end, b[1].end], [36666667, 56333334, 48000000])
            stock, trial = [read(fifo(t), 60, 0, 2, (50*MS,)) for t in (a, b)]
            self.assertEqual((stock.horizons, trial.horizons), ((1,), (2,)))
            self.assertEqual((stock.overwrites, trial.overwrites), (0, 1))
            lost = feedback(calls, trial.steps)
            self.assertEqual(lost.absent, {calls[0].feedback})
            self.assertEqual(lost.deferred, set(range(1, n+1)))
            self.assertEqual(lost.unknown, set())
            self.assertEqual(calls[1].latest, m)
            sent = [45000001] * 128
            self.assertEqual(fifo(a, sent).dispatch, sent)
            self.assertEqual(fifo(b, sent).dispatch, [48000000] * 128)
            self.assertEqual([read(fifo(t, sent), 60, 12666667, 2).ack_times[0] for t in (a, b)],
                             [46000000, 62666667])
            with self.assertRaises(ValueError):
                fifo(b, sent + [45000002])

    def test_order_at_due_and_exchange(self):
        ticks = schedule(self.cases["500"][:2], [LATE, CHEAP], True)
        early = fifo(ticks, [PERIOD], True)
        late = fifo(ticks, [PERIOD], False)
        self.assertEqual((early.targets, late.targets), ([1], [2]))
        self.assertEqual((len(early.packets), len(late.packets)), (2, 3))
        at = ticks[0].end
        # One tick publication and a command-only republish at the same instant.
        for order in range(3):
            v = read(late, 60, at - offset(2), order, (at,))
            self.assertEqual(v.horizons, (int(order != 0),))
            self.assertEqual(v.ack_times[0] == at, order == 2)
            self.assertEqual(v.steps[-1], 2)

    def test_later_ids_need_retention_data(self):
        calls = self.cases["500"][:13]
        loss = feedback(calls, [0, *range(1, 12), 13])
        self.assertEqual(loss.unknown, set(calls[11].new))
        self.assertEqual(loss.deferred, set())
