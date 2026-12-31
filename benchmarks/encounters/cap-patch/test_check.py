"""Small geometry and corruption checks on the saved experiment."""
import copy
import math
import unittest

import check as c


class CapTrial(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        table = c.rows(c.ROOT)
        cls.diagonal = ('diagonal', '0', '1', '0', '0', '0.005843', 'direct', 'patch')
        cls.history = table[cls.diagonal]

    def test_tilt_and_ownership(self):
        theta = 0.005843
        x = (1., 0., 0.)
        u = (math.cos(theta), math.sin(theta), 0.)
        depth = c.R*math.sin(theta) - c.H*(1-math.cos(theta))
        d = (2*c.H, 0., 0.)
        for a, b in ((x, u), (u, x)):
            low, high = c.finite(d, a, b)
            opposite, plane = c.finite(d, b, a)
            self.assertAlmostEqual(max(low, opposite), depth, places=13)
            self.assertAlmostEqual(min(high, plane), depth, places=13)

    def test_a_plane_alone_can_claim_false_penetration(self):
        x = (1., 0., 0.)
        lower, upper = c.finite((2*c.H-0.001, 2*c.R+0.1, 0.), x, x)
        self.assertGreater(upper, c.LIMIT)
        self.assertEqual(lower, 0.)

    def test_missing_transfer(self):
        bad = copy.deepcopy(self.history)
        row = next(p for p in bad['points'] if p['kind']=='solved' and p['jx']>0)
        row['jx'] += 0.001
        with self.assertRaises(AssertionError):
            c.inspect(self.diagonal, bad)

    def test_discarding_the_uncorrected_commit(self):
        bad = copy.deepcopy(self.history)
        commit, published = [p for p in bad['poses'] if p['phase'] in ('commit', 'publish')]
        self.assertGreater(c.geometry(commit)[0], c.LIMIT)
        self.assertLess(c.geometry(published)[1], c.POSE)
        commit.update({k: published[k] for k in ('dx','dy','dz')})
        # The underlying pose record has to agree with the next solve.
        with self.assertRaises(AssertionError):
            c.inspect(self.diagonal, bad)


if __name__ == '__main__':
    unittest.main()
