"""Protocol checks on a historical contested fixture and mutated copies only."""
import unittest
from cancel import (LEDGER, Probe, boundary, discard, measure, restore, simulate)
from replay import load_blocks


def variant(p, change):
    return Probe(p.b, [change(r) for r in p.records], p.cuts)


class Protocol(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.blocks = {q.b.batch: q for q in load_blocks(LEDGER/'base/contest.raw')}
        cls.p = cls.blocks[177]  # test only, never a cost input

    def test_later_winner_before_cancellation(self):
        p = self.p
        drops, live, elapsed, held, work = simulate(p, 'equal')
        self.assertEqual([h.slot for h in live], [8, 10])
        self.assertEqual((p.stop, p.e.kind, p.e.value), (10, 1, p.jobs[10].reached))
        self.assertEqual(list(drops), [9])
        self.assertEqual(drops[9], (boundary(p.jobs[9], 2, 'equal'), 2, 10))
        self.assertIsNone(discard(p.jobs[9], live[:1], 'equal'))
        self.assertEqual(p.expected.unclaimed, tuple(range(8)))
        self.assertEqual(p.expected.restored, (8, 9))
        self.assertEqual(elapsed, held)
        self.assertEqual(work, elapsed)
        self.assertEqual(p.join - elapsed, drops[9][0] + p.tail)
        with self.assertRaisesRegex(ValueError, 'corrupt'):
            restore(p, drops, live, omit=9)
        with self.assertRaisesRegex(ValueError, 'corrupt'):
            restore(p, {**drops, 11: drops[9]}, live)
        with self.assertRaisesRegex(ValueError, 'incorrect'):
            p.stock(bug=True)

    def test_cancel_report_is_not_an_interruption(self):
        p = self.p
        # A new higher report comes before slot 8's *next* segment.
        def change(r):
            if type(r).__name__ == 'J' and r.slot == 8:
                return r._replace(end=p.join-1000, segments=2)
            if type(r).__name__ == 'H':
                return r._replace(first=int(r.slot==10), when=p.join-500 if r.slot==8 else r.when)
            return r
        q = variant(p, change)
        drops, live, elapsed, held, _ = simulate(q, 'equal')
        self.assertIn(8, drops)
        self.assertEqual([h.slot for h in live], [10])
        self.assertEqual(held, 0)
        self.assertEqual(q.join - elapsed, max(drops[8][0]+500, drops[9][0]) + q.tail)
        with self.assertRaisesRegex(ValueError, 'false report'):
            restore(q, drops, live + [q.first._replace(slot=8)])

    def test_same_time_both_orders(self):
        for first in (8, 10):
            p = self.p
            q = variant(p, lambda r: r._replace(when=p.signals[10], first=int(r.slot==first))
                        if type(r).__name__ == 'H' else r)
            drops, live, *_ = simulate(q, 'equal')
            self.assertEqual((live[0].slot, q.stop, drops[9][2]), (first, 10, 10))
            self.assertEqual(q.expected, p.expected)

    def test_strict_poll_ties_and_missing_boundaries(self):
        j = self.p.jobs[9]._replace(begin=1000, end=1400, segments=4)
        h = self.p.first._replace(slot=10, when=1100)
        self.assertEqual(discard(j, [h], 'equal'), (1200, 2, 10))
        self.assertEqual(discard(j, [h], 'front'), (1160, 1, 10))
        self.assertEqual(discard(j, [h], 'back'), (1160, 2, 10))
        self.assertIsNone(discard(j, [h._replace(when=1300)], 'equal'))
        self.assertIsNone(discard(j, [h._replace(slot=9)], 'equal'))
        for k in (0, 1):
            self.assertIsNone(discard(j._replace(segments=k), [h], 'equal'))
        self.assertIsNone(discard(j, [h], 'lag500'))
        self.assertIsNone(discard(j, [h], 'stale'))
        self.assertIsNone(discard(j, [h._replace(batch=j.batch-1)], 'equal'))

    def test_controls(self):
        p = self.p
        _, live, *_ = simulate(p, 'equal')
        self.assertIsNone(discard(p.jobs[9], live, 'equal', 'Oldest'))
        self.assertIsNone(discard(p.jobs[9]._replace(claim=0), live, 'equal'))
        self.assertIsNone(discard(p.jobs[9]._replace(phase=1), live, 'equal'))
        self.assertEqual(measure(self.blocks[36], None)['polls'], 0)
        full = measure(self.blocks[178], None)
        self.assertGreater(full['complete_polls'], 0)
        self.assertEqual(full['equal_jobs'], 0)
        self.assertEqual(full['reached'], full['polls'])

    def test_missing(self):
        p = self.p
        for key in 'JSHQI':
            r = next(x for x in p.records if type(x).__name__ == key)
            with self.assertRaises(ValueError):
                Probe(p.b, [x for x in p.records if x!=r], p.cuts)


if __name__ == '__main__':
    unittest.main()
