"""Synthetic angular controls and fixed material witnesses, with no engine run."""
import unittest

from rim import remaining, results, wave


class Rim(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tables = results()

    def test_piecewise_extrema(self):
        # Head-on closure, a wholly opening set, and a sign change whose
        # cusp beats either unconstrained stationary point.
        for g, p, expected in [
            ((.3, 0., 0.), (.12, 0., 0.), .18),
            ((.3, 0., 0.), (-.12, 0., 0.), .30),
            ((.3, .2, 0.), (0., .4, 0.), .30),
            ((.3, 0., .2), (0., 0., .4), .30),
            ((.3, .2, 0.), (.8, 0., 0.), 0.),
            ((-.3, .2, 0.), (.8, 0., 0.), -.10),
        ]:
            self.assertAlmostEqual(remaining(g, p)[0], expected)
        self.assertEqual(wave((3., .01, 2., 0., 7., 0.)), (.01, 0., 0.))

    def test_same_spoke_and_opposite(self):
        labels = self.tables['labels']
        for speed, last in [(250, '103'), (500, '61')]:
            for stage in ['cross', 'material']:
                selected = {r['label']:r for r in labels if r['speed']==speed
                            and r['stage']==stage and (stage=='cross' or r['seq']==last)}
                hot, cold = selected['20X+Z'], selected['opposite']
                self.assertGreater(hot['rigid_m'], .300)
                self.assertGreater(hot['footprint_margin_m'], .1)
                self.assertGreater(hot['unaccounted_m'], .130)
                self.assertAlmostEqual(hot['travel_m'], hot['elastic_m']+hot['set_m'])
                self.assertLess(cold['set_m'], 0.)
                self.assertLess(cold['rigid_m'], 0.)
                self.assertEqual(cold['unaccounted_m'], cold['rigid_m'])

    def test_no_future_set_or_reused_energy(self):
        for speed, count in [(250, 11), (500, 6)]:
            rows = [r for r in self.tables['rim'] if r['speed']==speed]
            flow = [r for r in self.tables['flow'] if r['speed']==speed]
            self.assertEqual(len(flow), count)
            self.assertEqual(rows[1]['set_max_m'], 0.)
            self.assertGreater(rows[1]['residual_m'], .100)
            self.assertLess(rows[2]['residual_m'], .100)
            self.assertEqual(flow[0]['wear0'], '0')
            self.assertGreater(float(flow[0]['wear1']), 0.)
            self.assertEqual(flow[-1]['opened'], 'true')
            self.assertEqual(flow[-1]['left_J'], 0.)
            self.assertAlmostEqual(sum(r['spent_delta_J'] for r in flow),
                                   float(flow[-1]['spent_total_J']), places=5)
            self.assertEqual(rows[-2]['rigid_upper_m'], rows[-1]['rigid_upper_m'])
            self.assertGreater(rows[-1]['min_budget_m'], .131)
            self.assertLess(rows[-1]['grid_upper_m'], .132)
            for row in rows:
                self.assertLessEqual(row['grid_lower_m']-1e-12, row['residual_m'])
                self.assertGreaterEqual(row['grid_upper_m']+1e-12, row['residual_m'])

    def test_transfer_and_engine_spin(self):
        for c in self.tables['cut']:
            self.assertGreater(c['tank_side_kgm2'], c['tank_axial_kgm2'])
            self.assertGreater(c['engine_axial_kgm2'], c['engine_side_kgm2'])
            self.assertLess(c['transfer_m'], 1e-9)
            self.assertEqual(c['solve_m'], 0.)
            self.assertLess(c['solve_error_Ns'], 1e-6)
            self.assertLess(c['angular_impulse_error_Nms'], 1e-6)


if __name__ == '__main__':
    unittest.main()
