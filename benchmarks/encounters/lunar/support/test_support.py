"""Negative controls and isolated checks for the reported measurements."""
import unittest

from check import check_identity, rows, HERE
from motion import norm, sub
from surface import B, H, R, closest, measure


class Sphere:
    def gap(self,t,p):
        return norm(p)-R

    def gaps(self,t,points):
        return [self.gap(t,p) for p in points]


class Audit(unittest.TestCase):
    def test_flat_survey(self):
        # The center, not a rim point, must win on a level sphere.
        for gap in [-.0001,.0001]:
            r = measure(Sphere(),0,(0,R+2,0),(0,R+H+gap,0),(0,1,0),32)[0]
            self.assertEqual(r['radius'],0.)
            for name in ('radial','patch','local_normal'):
                self.assertAlmostEqual(r[name],gap,places=8)

    def test_translated_support(self):
        p = closest((7,-100,4),(2,10,4),(0,1,0))
        self.assertLess(norm(sub(p,(2+B,10-H,4))),1e-12)

    def test_disallowed_substitutions(self):
        row = dict(step='3',owner='0',index='2',stage='arrival',end_s='0.002',
                   source_id='2',mass='250',revision='0',edited='0',
                   length=str(2*H),radius=str(B),top=str(B))
        frame = dict(step='3',owner='0',index='2',stage='arrival',time_s='0.002',
                     full='0',substrate='0',selected='0',v1='0',mass='1050')
        check_identity(row,frame,2)
        for key,value in [('time_s','0.0021'),('stage','response'),('index','1'),('selected','1')]:
            with self.assertRaises(AssertionError):
                check_identity(row,{**frame,key:value},2)

    def test_expected_signs_and_limits(self):
        for r in rows(HERE/'surface.csv'):
            self.assertGreaterEqual(float(r['patch']),-.18)
            landing = r['case']=='ground-landing'
            wet = (r['stage']!='initial' if landing else r['stage'] in
                   ('slide','34-arrival','35-response','38-tick'))
            for field in ('inset','radial','local_normal'):
                self.assertEqual(float(r[field])<0, wet)
            self.assertAlmostEqual(float(r['radial']),sum(float(r[k]) for k in
                ('patch','feature','curvature','stencil','relief')),places=6)


if __name__ == '__main__':
    unittest.main()
