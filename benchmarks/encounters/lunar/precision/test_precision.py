"""No binary or flight observer required. Invoke with python3 -B."""
import csv
from fractions import Fraction
import unittest

from detect import Search, TIERS, front
from directed import I, ONE, Open, TAU, atan, rat, stored, trig
from field import HERE, Field, R, noise, crater, src
from planes import Pads
from model import Moon


def rows(file):
    with (HERE/(file+'.csv')).open() as f:
        return list(csv.DictReader(f))


class Precision(unittest.TestCase):
    def inside(self,v,x):
        self.assertLessEqual(v.l,x*ONE)
        self.assertGreaterEqual(v.h,x*ONE)

    def test_primitives(self):
        for a in [-5,-1,0,2,10]:
            for b in [1,2,7,13]:
                x,y = rat(a,7),rat(b,13)
                self.inside(x*y,Fraction(a*b,91))
                self.inside(x/y,Fraction(a*13,b*7))
                self.inside(y.sqrt().sq(),Fraction(b,13))
        self.inside(stored('0.1'),Fraction(1,10))
        self.inside(stored('0.1'),Fraction.from_float(.1))
        self.inside(TAU,Fraction('6.28318530717958647692528676655900576839433879875'))
        for j,(s,c) in enumerate(((0,1),(1,0),(0,-1),(-1,0),(0,1))):
            sine,cosine = trig(TAU*j/4)
            self.inside(sine,s)
            self.inside(cosine,c)
        with self.assertRaises(Open):
            atan(rat(1,2))

    def test_seam_union(self):
        x = rat(1,10**12)
        band = I(-x.h,x.h)
        for layer in (lambda p,m: noise(p,21,19,m),
                      lambda p,m: crater(p,(rat(0),rat(1),rat(0)),155,23,m)):
            m = [0,0]
            outer = layer((band,rat(R),band),m)
            self.assertIn(sum(m),(4,18))
            for left in (-1,1):
                for right in (-1,1):
                    y = layer((left*x,rat(R),right*x),[0,0])
                    self.assertLessEqual(outer.l,y.l)
                    self.assertGreaterEqual(outer.h,y.h)
        with self.assertRaises(Open):
            I(-1,1).cell()
        with self.assertRaises(Open):
            noise((I(-100*ONE,100*ONE),rat(R),rat(0)),21,19,[0,0])

    def test_guarded_inputs(self):
        with self.assertRaises(Open):
            Field((rat(0),rat(0),rat(R)))
        for x in ('edited','revision','wz','turn_x','vx'):
            p = dict(edited='0',revision='0',stage='initial',owner='0',ax='0',ay='1',az='0')
            r = {k+j:'0' for k in ('','w','l','drift_','turn_','v') for j in 'xyz'}
            r['y'] = str(R)
            (p if x in p else r)[x]='1000'
            y = Search(Moon([(p,r)]*3,dict(body='Moon'),0.),20).run()
            self.assertEqual((y['status'],y['total']),('open',0))
        self.assertEqual(Search(Pads([],False),20).run()['reason'],'unmarked')

    def test_time_exclusion_signs(self):
        self.assertEqual(front(4000,rat(1,1000000).l),4998)
        self.assertLess(front(4000,rat(-1,1000000).l),4000-1000/.35)
        self.assertEqual(front(0,rat(-1,1000000).l),0)

    def test_ties_switch_and_exhaustion(self):
        for speed,winner in ((4,1),(5,0)):
            p = [(0,rat(5,8),rat(1,1000),rat(-speed,10),rat(0),rat(0)),
                 (1,rat(5,8),rat(2,1000),rat(-1),rat(0),rat(0))]
            row = Search(Pads(p),320).run()
            self.assertEqual((row['status'],row['solid']),('bracket',winner))
            for n in range(row['total']+1):
                r = Search(Pads(p),n).run()
                self.assertEqual(r,Search(Pads(p[::-1]),n).run())
                self.assertEqual(r['total'],n)
                if n<row['total']:
                    self.assertEqual((r['status'],r['reason']),('open','budget'))
                self.assertLessEqual(r['prefix_ns'],2000000)
                self.assertTrue(r['upper_ns']=='' or r['upper_ns']>=2000000)

    def test_control_truth(self):
        for r in rows('planes'):
            case = r['case']
            if case in ('near-known','separate'):
                self.assertEqual(r['status'],'clear')
            elif case=='approach' and int(r['budget'])>=320:
                self.assertEqual(r['status'],'bracket')
                self.assertLess(int(r['prefix_ns']),2000000)
                self.assertGreater(int(r['upper_ns']),2000000)
            else:
                self.assertEqual(r['status'],'open')

    def test_results_and_audit(self):
        import hashlib
        for file in (HERE/'inputs.sha256',HERE.parent/'local/inputs.sha256'):
            for line in file.read_text().splitlines():
                digest,p = line.split()
                self.assertEqual(hashlib.sha256((src.ROOT/p).read_bytes()).hexdigest(),digest)
        audit = {(r['case'],r['budget']):r for r in rows('audit')}
        self.assertEqual(TIERS,(20,320,5120))
        cases = rows('results')
        self.assertEqual(len(cases),27)
        self.assertEqual(sum(x['budget']=='5120' and x['status']=='bracket' for x in cases),8)
        for r in cases:
            self.assertLessEqual(int(r['total']),int(r['budget']))
            self.assertEqual(int(r['total']),1+6+int(r['material']))
            self.assertLessEqual(float(r['max_width_pm']),1000)
            if r['budget']=='20':
                self.assertEqual(r['status'],'open')
            if r['status']=='open':
                self.assertEqual(r['reason'],'budget')
                continue
            a = audit[r['case'],r['budget']]
            self.assertTrue(all(float(a[f'floor{i}_nm'])>0 for i in range(3)))
            self.assertLess(float(a['K_verify'])*1.05,float(r['K']))
            if r['status']=='bracket':
                self.assertEqual(a['epoch_ns'],r['prefix_ns'])
                self.assertEqual(a['upper_ns'],r['upper_ns'])
                self.assertLess(float(a['hi_upper_nm']),0)
                self.assertLessEqual(int(a['upper_ns'])-int(a['epoch_ns']),1000)
                self.assertEqual((a['time_gate'],a['space_gate'],a['executable']),
                                 ('True','True','unresolved'))
            else:
                self.assertEqual((r['case'],r['prefix_ns']),('ground-slow-away','12000000'))


if __name__=='__main__':
    unittest.main()
