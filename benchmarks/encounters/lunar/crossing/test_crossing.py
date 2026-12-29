"""Offline checks of interpolation, material identity and committed evidence."""
import itertools
import unittest
import crossing as cr


def rows(key):
    return cr.check.rows(cr.HERE/(key+'.csv'))


class Crossing(unittest.TestCase):
    def test_secant(self):
        # Positive endpoints can enclose penetration. A stationary minimum and
        # monotone fall are both tight examples of the interpolation charge.
        self.assertAlmostEqual(cr.temporal_floor(.1, .1, 1., 2.), -.15)
        self.assertEqual(cr.temporal_floor(3., 1., 1., 2.), 1.)
        for slope in (-4., -1., -.7, -.1, 0., .4, 1., 2.):
            f = lambda x: .1+slope*x+x*x
            self.assertAlmostEqual(cr.temporal_floor(f(0), f(1), 1., 2.),
                                   f(max(0., min(1., -slope/2))))

    def test_profile_and_launch(self):
        self.assertEqual(cr.RING_OFFSET, 2.**-23)
        self.assertEqual(cr.digest(cr.SUPPORT/'launch.csv'), rows('identity')[0]['sha256'])
        for name in cr.CASES:
            placed = [x for x in rows('placement') if x['case']==name]
            self.assertEqual([int(x['iteration']) for x in placed], [1,2,3,4])
            self.assertLess(float(placed[-1]['remaining_m']), 3e-8)
            for x in rows('compare'):
                self.assertLess(abs(float(x['held_patch_m'])-float(x['reconstructed_m'])), 5e-8)

    def test_complete_prefix(self):
        for name in cr.CASES:
            b = {x['surface']:x for x in rows('brackets') if x['case']==name}
            cover = [x for x in rows('cover') if x['case']==name and x['interval']=='prefix']
            self.assertEqual(sorted((int(x['solid']), x['band']) for x in cover),
                             list(itertools.product(range(3), ('bottom','side','top'))))
            for x in cover:
                self.assertEqual(float(x['start_s']), 0)
                self.assertEqual(x['end_s'], b['field']['lo_s'])
                self.assertGreater(float(x['lower_m']), 0.)
            for x in b.values():
                self.assertGreater(float(x['clear_lower_m']), 0.)
                self.assertLess(float(x['inside_upper_m']), 0.)
            first, second = ('field','patch') if name=='ground-landing' else ('patch','field')
            self.assertLess(float(b[first]['hi_s']), float(b[second]['lo_s']))

    def test_two_conflicts(self):
        for x in rows('conflict'):
            f,p = float(x['field_bound_m']), float(x['patch_bound_m'])
            self.assertLess(float(x['start_s']), float(x['end_s']))
            self.assertTrue(f < -.00018 and p > 0 if x['case']=='ground-landing'
                            else p < -.00018 and f > 0)

    def test_layouts_and_negative_controls(self):
        layouts = rows('sparse')
        self.assertEqual(len(layouts), 8)
        unresolved = [x for x in layouts if float(x['definite_miss_us'])==0]
        self.assertEqual([(x['case'],x['rim'],x['phase_cells']) for x in unresolved],
                         [('ground-landing','32','0.5')])
        for x in layouts:
            self.assertEqual(int(x['bisect_queries']), 25*int(x['per_pose']))
            self.assertGreater(float(x['prefix_lower_m']), 0.)
            self.assertLess(float(x['hi_upper_m']), 0.)
            self.assertLess(float(x['depth_upper_m']), .00018)
        for x in rows('controls'):
            self.assertGreater(abs(float(x['patch_at_arrival_m'])), 1e-5)


if __name__ == '__main__':
    unittest.main()
