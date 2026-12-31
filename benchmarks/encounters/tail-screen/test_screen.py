"""Counterexamples for the offline split and worker reduction."""
from collections import Counter
import unittest

from reduce import Job, classify, pool, shadow_clock
from sensitivity import price


def claim(i, target=10, end=10, terminal=1):
    return Job(i, target, end, [1, 1, 0, 0, 0], [terminal, terminal, 0, 0, 0])


class Screen(unittest.TestCase):
    def setUp(self):
        self.batch = [10, 10, 1, 1, 3, '101']
        self.jobs = [claim(i) for i in (2, 1, 0)]

    def test_earlier_stop_is_not_pending(self):
        self.jobs[1] = claim(1, end=9, terminal=0)
        self.jobs[2].extra = True
        self.assertEqual(shadow_clock(self.batch, self.jobs), 9)
        c = Counter()
        classify(c, self.batch, self.jobs, 'floor')
        self.assertEqual((c['early_segments'], c['speculative'], c['staged_passes']), (2, 1, 0))
        self.jobs[1].tail[0] = 1
        with self.assertRaises(AssertionError):
            shadow_clock(self.batch, self.jobs)

    def test_oldest_replays_the_suffix(self):
        self.batch[3] = 0
        jobs = [claim(0), claim(1, end=9, terminal=0), claim(2, 9, 9)]
        self.assertEqual(shadow_clock(self.batch, jobs), 9)
        c = Counter()
        classify(c, self.batch, jobs, 'inner')
        self.assertEqual(c['early_segments'], 1)
        jobs[-1].target = 10
        with self.assertRaises(AssertionError):
            shadow_clock(self.batch, jobs)

    def test_same_endpoint_must_finish_every_arm(self):
        self.jobs[0].lane = 'last'
        c = Counter()
        classify(c, self.batch, self.jobs, 'full')
        self.assertEqual(c['staged_resumed'], 3)
        self.assertEqual((c['staged_passes'], c['staged_joins']), (2, 1))
        self.assertEqual(c['early_segments'] + c['late_segments'], 0)

    def test_late_discard_excludes_pair_members(self):
        for decision in ('prefix', 'zero', 'sweep'):
            c = Counter()
            classify(c, self.batch, self.jobs, decision)
            self.assertEqual((c['staged_resumed'], c['late_segments']), (2, 1))
            self.assertEqual((c['simple_resumed'], c['simple_passes']), (3, 1))

    def test_pool_uses_traversal_priority(self):
        raw = ['W 1', 'J 1 10 8 1 1 0 0 0 0 0 0 0 0',
               'W 1', 'J 2 10 9 2 1 0 0 0 0 0 0 0 0']
        jobs = pool([1, 3, 2, 2], iter(raw))
        self.assertTrue(jobs[1].extra)
        self.assertEqual(jobs[0].lane, 'last')
        self.assertEqual(shadow_clock(self.batch, jobs), 9)
        with self.assertRaises(AssertionError):
            pool([1, 3, 1, 2], iter(raw))

    def test_shorter_companion_is_out_of_scope(self):
        c = Counter()
        classify(c, [10, 9, 0, 0, 3, '111'], self.jobs, 'inner')
        self.assertEqual(c['saved_contexts'], 0)

    def test_join_penalty_includes_empty_savings(self):
        c = Counter(path_segments=10, staged_passes=2, staged_joins=1)
        self.assertAlmostEqual(price(c, 'staged', .5, .1, .25), -4.5)


if __name__ == '__main__':
    unittest.main()
