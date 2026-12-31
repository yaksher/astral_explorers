"""Small geometry and tamper checks for the offline comparison."""
import copy
import unittest

import check as r


class Rim(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.table = r.read()
        cls.key = ('diagonal', '0', '1', '0', '0', '0.005843', 'direct', 'rim')

    def test_material_point(self):
        pose = self.table[self.key]['poses'][0]
        vn, arm = r.minimum(pose)
        self.assertAlmostEqual(vn, -0.625)
        self.assertAlmostEqual(r.c.norm(arm), r.c.R)
        self.assertAlmostEqual(arm[0], 0.)
        self.assertAlmostEqual(arm[1], -arm[2])
        self.assertLess(arm[1], 0.)
        other = self.table[(self.key[0],'1')+self.key[2:]]['poses'][0]
        self.assertEqual(r.minimum(other), (vn, r.c.mul(arm,-1)))

    def test_swivel(self):
        bad = copy.deepcopy(self.table[self.key])
        anchor = next(x for x in bad['points'] if x['kind']=='rim')
        anchor['ay'] += 1e-6
        with self.assertRaises(AssertionError):
            r.inspect(self.key, bad)

    def test_omitted_loss(self):
        bad = copy.deepcopy(self.table[self.key])
        row = next(x for x in bad['points'] if x['kind']=='solved')
        row['loss'] = 0.
        with self.assertRaises(AssertionError):
            r.inspect(self.key, bad)

    def test_free_end_axis(self):
        bad = copy.deepcopy(self.table[self.key])
        for p in bad['poses']:
            if p['phase'] in ('commit','publish'):
                p['nay'] += 1e-4
        with self.assertRaises(AssertionError):
            r.inspect(self.key, bad)

    def test_slow_loss_without_event(self):
        key = ('slow', '0', '0.02', '0', '0', '0.005843', 'split', 'rim')
        result = r.inspect(key, self.table[key])
        self.assertGreater(result['loss_J'], 0.)
        self.assertEqual((result['loads'], result['starts'], result['event_J']), (1,0,0.))
        bad = copy.deepcopy(self.table[key])
        bad['work'][-1]['starts'] = 1
        bad['poses'][-1]['events'] = bad['poses'][-2]['events'] = 1
        with self.assertRaises(AssertionError):
            r.inspect(key, bad)

    def test_preserve_positive_gap(self):
        key = ('gap', '0', '1', '0', '0.0001', '0.00025', 'direct', 'rim')
        result = r.inspect(key, self.table[key])
        self.assertEqual(result['first_push_s'], .00025)
        self.assertGreater(result['published_m'], r.c.POSE)


if __name__ == '__main__':
    unittest.main()
