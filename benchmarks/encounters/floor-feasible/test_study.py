"""Regression checks for a failed position-only intervention."""
import csv
import random
import unittest

from capture import read
from study import (BASE, HERE, INPUT, PAIR, Data, encode, one, point,
                   reduce, report, wall)
from geometry import add, cylinder_lower, mul, unit


class Feasibility(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.d=Data()
        cls.rows={}
        for name,data in reduce(cls.d):
            assert (HERE/'results'/(name+'.csv')).read_bytes()==data
            cls.rows[name]=list(csv.DictReader(data.decode().splitlines()))

    def test_same_material_reentry(self):
        history=self.rows['history']
        early=[r for r in history if r['site']=='rim4404' and r['tick']=='43']
        self.assertTrue(float(early[3]['selected'])>.010 and float(early[4]['selected'])<-.036)
        self.assertTrue(all(r['shift']=='0.0' and r['separating']=='1' for r in early))
        self.assertLess(float(early[-1]['full_upper']),-.012)
        points=[r for r in self.rows['material'] if r['point']=='fresh']
        relevant=[r for r in points if r['seq'] in ('4397','4403','4404')]
        self.assertEqual({r['journal'] for r in relevant},{'12'})
        self.assertEqual(len({r['arm_local'] for r in relevant}),1)
        self.assertEqual([round(float(r['full_m'])*1000,2) for r in relevant[-8:]],
                         [1.85,-32.28,9.15,-26.33,-61.68,-96.9,-131.99,976.39])
        self.assertEqual([r['full_m'] for r in relevant],[r['selected_m'] for r in relevant])

    def test_analytic_bounds_and_point_samples(self):
        d=self.d
        free=d.free('4404','27')
        t=float(free['time'])
        bed=d.beds['12']
        rng=random.Random(4404)
        for result in self.rows['feasibility']:
            p=point(free,d.sites['27',result['site']])
            bound=bed.upper(p,t,.1,64)
            self.assertLessEqual(max(bound),-.027)
            self.assertTrue(all(a<=b for a,b in zip(bound,bed.upper(p,t,.1,1))))
            for _ in range(24):
                n=unit(tuple(rng.uniform(-1.,1.) for _ in range(3)))
                sample=bed.gaps(add(p,mul(n,.1)),t)
                self.assertTrue(all(a<=b for a,b in zip(sample,bound)))
        other=d.free('4404','29')
        lower=cylinder_lower(other,t,bed)
        self.assertGreater(min(lower),.184)
        for i in range(8):
            p=point(other,wall(other,i*32,0))
            self.assertTrue(all(a>=b for a,b in zip(bed.gaps(p,t),lower)))

    def test_neighbors_and_displacement(self):
        main=[r for r in self.rows['neighbors'] if r['seq']=='4404']
        for body in PAIR:
            others=[r for r in main if r['moving']==body]
            self.assertEqual({int(r['neighbor']) for r in others},set(range(31))-{27,29})
            self.assertEqual(len({(r['neighbor'],r['i']) for r in others}),120)
            for key in ('free_ball_m','actual_m','accepted_ball_m','split_m'):
                self.assertGreater(min(float(r[key]) for r in others),2.99)
        first,hit,last=self.rows['pair']
        self.assertGreater(float(first['inner']),.001)
        self.assertGreater(float(hit['remaining27']),.978)
        self.assertGreater(float(hit['remaining_both']),.878)
        self.assertGreater(float(last['whole_clearance']),.244)
        self.assertLess(float(hit['overlap_by_m']),.064)

    def test_work_and_recovery(self):
        rows=[r for r in self.rows['energy'] if r['seq']=='4404']
        ground=[r for r in rows if r['phase']=='ground' and r['id']=='27']
        self.assertEqual([r['touching'] for r in ground],['false']*3+['true'])
        self.assertTrue(all(float(r['impulse_Ns'])==float(r['shift_m'])==0 for r in ground[:-1]))
        self.assertAlmostEqual(float(ground[-1]['net']),241541.8976,places=3)
        self.assertEqual(sum(float(r['impulse_Ns']) for r in rows if r['phase']=='coupled'),0.)
        self.assertAlmostEqual(sum(float(r['net']) for r in rows if r['phase']=='split'),17.23768,places=4)
        stages={r['seq']:r for r in self.rows['timeline']}
        self.assertGreater(float(stages['4454']['lower']),.352)
        self.assertLess(float(stages['4502']['upper']),-.611)
        self.assertLess(float(stages['4404']['closing']),-15.29)
        self.assertGreater(float(stages['4078']['normal_Ns']),899191.)

    def test_separate_controls(self):
        for name,rows in report.report(BASE).items():
            self.assertEqual(encode(rows),(BASE/(name+'.csv')).read_bytes())
        before,after=[r for r in read(BASE/'controls.csv') if r['label'] in ('before-cut','new-pair')]
        self.assertTrue(all(float(r['lower_m'])>.5685 for r in [before,after]))
        self.assertLess(float(after['cap_jump_m']),2e-9)
        slow=INPUT/'rest-pair'
        a,b=read(slow/'transition.csv')
        self.assertEqual((a['separating'],b['separating']),('1','0'))
        self.assertGreater(float(b['direct']),.826)
        self.assertGreater(float(b['net']),13581.)
        wall_after=one(r for r in read(slow/'wall.csv') if r['time']==b['time'] and
                       r['phase']=='bed' and r['minimum']=='direct')
        self.assertLess(float(wall_after['direct']),-.196)
        rows=read(INPUT/'projected-hit/results/ground.csv')
        p,q=[r for r in rows if r['seq']=='20' and r['stage'] in ('p11','p12')]
        self.assertEqual(float(p['shift_m']),0.)
        self.assertTrue(1.15140<float(q['shift_m'])<1.15142)
        self.assertLess(float(q['normal_Ns']),.001)


if __name__=='__main__':
    unittest.main()
