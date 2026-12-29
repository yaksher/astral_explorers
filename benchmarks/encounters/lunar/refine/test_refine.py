"""Offline regression checks independent of the private terrain reader."""
import csv
from dataclasses import replace
from math import isinf, sqrt
from pathlib import Path
import unittest

from detector import BUDGETS, Detector, Domain, Frustum, HORIZON, first


def rows(name):
    with Path(__file__).with_name(name+'.csv').open() as f:
        return list(csv.DictReader(f))


BODY = Frustum(0, (0, 0, .5), (0, 0, 1), (1, 0, 0), (0, 1, 0), 1., .625, .625)
PLANE = Domain(.5, level=True, acceleration=0.)


class Refine(unittest.TestCase):
    def test_quadratic_dip_and_tangent(self):
        # Both endpoints are positive. The lower parabola can still touch or cross.
        self.assertAlmostEqual(first(0., 1., .25, .25, 2.), .5-1e-9)
        self.assertAlmostEqual(first(0., 1., .2, .2, 2.), .5-sqrt(.05)-1e-9)
        self.assertTrue(isinf(first(0., 1., .26, .26, 2.)))
        self.assertEqual(first(0., 1., 0., 1., 0.), 0.)

    def test_unsupported_without_queries(self):
        def fail(*args):
            self.fail('unsupported request evaluated a site')
        for changes in [dict(edited=True), dict(rigid=False), dict(smooth=False),
                        dict(local=False), dict(speed=8000.), dict(acceleration=114.)]:
            result = Detector([BODY], fail, replace(PLANE, **changes), 20).search()
            self.assertEqual((result['status'], result['reason'], result['reads']),
                             ('unresolved', 'unsupported', 0))

    def test_budget_and_floor(self):
        for cap in (0, 1):
            r = Detector([BODY], lambda t,p: 1., PLANE, cap).search()
            self.assertEqual((r['status'], r['reason'], r['prefix_s']), ('unresolved','budget',0.))
        for value in (0., -1e-7, 1e-7, -1e-3, float('nan')):
            r = Detector([BODY], lambda t,p: value, PLANE, 20).search()
            self.assertEqual(r['status'], 'unresolved')

    def test_tied_bodies_and_an_earlier_body(self):
        def gap(t, p):
            return p[2]+.002-.5*t
        tie = replace(BODY, key=1)
        earlier = replace(BODY, key=2, center=(0., 0., .499))
        def solve(*parts):
            return Detector(parts, gap, PLANE, 320).search()
        self.assertEqual(solve(tie, BODY), solve(BODY, tie))
        r = solve(tie, BODY, earlier)
        self.assertEqual(r, solve(earlier, BODY, tie))
        # This negative control did not isolate body 2. The root queue still
        # preserves its earlier arrival, preventing acceptance of the late tie.
        self.assertEqual((r['status'], r['reason']), ('unresolved','numerical-floor'))
        self.assertLess(r['prefix_s'], .002)
        self.assertGreater(r['prefix_s'], .00199)
        self.assertEqual(r['body'], 0)
        self.assertGreater(r['witness_s'], .004)
        self.assertGreater(r['span_us'], 2000)

    def test_ledger(self):
        results = rows('results')
        self.assertEqual(len(results), 9*len(BUDGETS))
        self.assertEqual(len(rows('flat')), 8*len(BUDGETS))
        for row in results+rows('flat'):
            self.assertLessEqual(int(row['reads']), int(row['budget']))
            if row['status']=='bracketed':
                self.assertTrue(0 < float(row['span_us']) <= 40)
            elif row['status']=='clear':
                self.assertEqual(float(row['prefix_s']), HORIZON)
                self.assertEqual(row['witness_s'], '')
            else:
                self.assertEqual(row['status'],'unresolved')
        self.assertTrue(all(r['status']=='unresolved' for r in results if int(r['budget'])<max(BUDGETS)))
        for r in rows('flat'):
            if r['case'] in ('rest','rest-unmarked','near-level','tangent'):
                self.assertEqual(r['status'],'unresolved')

    def test_reference_intervals(self):
        cases = {x['case']:x for x in rows('comparison')}
        for r in rows('results'):
            if r['status']=='bracketed':
                ref = cases[r['case']]
                self.assertLessEqual(float(r['prefix_s']),float(ref['lo_s']))
                self.assertGreaterEqual(float(r['witness_s']),float(ref['hi_s']))
                self.assertEqual((ref['T02_time'],ref['T02_space'],ref['patch_within']),
                                 ('False','True','False'))
        layouts = rows('layouts')
        self.assertEqual(len(layouts),8)
        self.assertEqual(sum(float(r['miss_us'])>0 for r in layouts),7)


if __name__ == '__main__':
    unittest.main()
