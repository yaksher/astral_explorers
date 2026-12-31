"""Small positive and negative controls for the offline regression."""
import csv
import gzip
import unittest
from pathlib import Path

import check


def rows(file):
    path = Path(__file__).with_name('results') / (file+'.csv.gz')
    with gzip.open(path, 'rt') as f:
        return list(csv.DictReader(f))


class Regression(unittest.TestCase):
    def test_return_crosses_twice_and_peaks_inside(self):
        curve = check.reference('return200')
        peak, t, _, _, inward, speed = check.limits(curve, 0., 1.)
        self.assertEqual((peak, t), (200e-6, check.T/2))
        self.assertLess(speed, 0.)
        g, outward = curve[1](1-inward/check.T)
        self.assertAlmostEqual(-g, check.BAND, places=14)
        self.assertAlmostEqual(outward, -speed, places=14)
        self.assertIsNone(check.limits(curve, 0.9, 1.)[2])

    def test_already_loaded_and_exact_equality(self):
        curve = check.reference('quad200')
        self.assertEqual(check.limits(curve, 0., 0.5)[2], check.T/2)
        self.assertEqual(check.limits(curve, 0.5, 1.)[2], 0.)
        self.assertEqual(check.limits(curve, 0.8, 1.)[4], 0.)

    def test_reversed_normal(self):
        pair = rows('pair')
        next(r for r in pair if r['reverse']=='true')['nx1'] = '1'
        with self.assertRaises(AssertionError):
            check.check_spans(pair, rows('sweep'))

    def test_retry_late(self):
        sweep = rows('sweep')
        next(r for r in sweep if r['case']=='fast' and r['decision']=='retry')['time'] = '0.0024'
        with self.assertRaises(AssertionError):
            check.check_spans(rows('pair'), sweep)

    def test_prefix_claims_a_second_pair(self):
        prefix = rows('prefix')
        prefix[-1]['focus'] = '1'
        with self.assertRaises(AssertionError):
            check.check_prefix(prefix)

    def test_published_depth_substituted_before_solve(self):
        live = rows('live')
        live[1]['static_depth'] = live[3]['static_depth']
        with self.assertRaises(AssertionError):
            check.check_live(live)

    def test_hidden_interior_point(self):
        path = rows('path')
        path[32]['plane'] = path[32]['gap'] = '0'
        with self.assertRaises(AssertionError):
            check.check_paths(path, rows('live'))


if __name__ == '__main__':
    unittest.main()
