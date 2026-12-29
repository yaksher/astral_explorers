"""Local checks without the retained observer or reader."""
import csv
from dataclasses import replace
from math import cos, isinf, sin, tau
from pathlib import Path
import unittest

from footprint import Bound, Outside, R, atlas, local, smooth_bounds
from run import old, ref, ROOT
from search import END, EPS, GOAL, Search, TIERS, first

HERE = Path(__file__).resolve().parent


def rows(file):
    with (HERE/(file+'.csv')).open() as f:
        return list(csv.DictReader(f))


BODY = old.Frustum(0,(-2.,0.,.5),(0.,0.,1.),(1.,0.,0.),(0.,1.,0.),1.,.625,.625)
SECOND = replace(BODY,key=1,center=(2.,0.,.5))
LEVEL = Bound(0.,0.,0.)
ORIGIN = (0.,0.,0.)


class Local(unittest.TestCase):
    def test_chords(self):
        self.assertTrue(isinf(first(.26,.26,1.)))
        self.assertEqual(first(.25,.25,1.),.5)
        self.assertAlmostEqual(first(.16,.16,1.),.2)
        self.assertAlmostEqual(first(.05,-.05,0.),.5)
        self.assertAlmostEqual(first(.125,-.625,-1.),.5)
        self.assertAlmostEqual(first(.75,-.25,-1.),.75**.5)
        self.assertEqual(first(.5,0.,-1.),1.)
        self.assertEqual(first(-1.,1.,0.),0.)

    def test_guarded_domain(self):
        for opts in ({},{'speed':.531},{'edited':True},{'rigid':False}):
            run = Search([BODY],self.fail,ORIGIN,320,**opts,
                         plane=LEVEL if opts else None).run()
            self.assertEqual((run['status'],run['reads']),('unresolved',0))
        for bodies in ([],[BODY,BODY],[replace(BODY,axis=(.5,0.,1.))],
                       [replace(BODY,top=-1.)],[replace(BODY,top=20.)]):
            run = Search(bodies,self.fail,ORIGIN,320,plane=Bound(.2,0.,0.)).run()
            self.assertEqual((run['status'],run['reads']),('unresolved',0))
        self.assertEqual(Search([BODY],lambda *_:float('nan'),ORIGIN,20,
                                plane=LEVEL).run()['reason'],'invalid')
        self.assertEqual(Search([BODY],lambda *_:-2*EPS,ORIGIN,20,
                                plane=LEVEL).run()['reason'],'initial-overlap')

    def test_terrain_edges(self):
        a = tau*(4.5/2048)
        with self.assertRaisesRegex(Outside,'atlas-edge'):
            atlas((sin(a),cos(a),0.),2.5)
        with self.assertRaisesRegex(Outside,'angular-domain'):
            local((0.,0.,R),2.5)
        with self.assertRaisesRegex(Outside,'domain'):
            local((0.,R,0.),10.)
        self.assertEqual(smooth_bounds(.74,1.,1.1,1.2),(0.,0.))
        self.assertEqual(smooth_bounds(0.,1.,-.5,1.5),(1.5,6.))

    def test_crossing_winner_and_ties(self):
        # Two disjoint pads with exact level metadata on each complete footprint.
        # The left pad starts closer but loses before onset. Then tie them at onset.
        for left_rate,winner in [(.1,1),(.25,0)]:
            def read(t,p):
                return p[2]+(.0005-left_rate*t if p[0]<0 else .001-.5*t)
            def evaluate(items,n):
                return Search(items,read,ORIGIN,n,plane=LEVEL).run()
            result = evaluate([BODY,SECOND],320)
            self.assertEqual(result,evaluate([SECOND,BODY],320))
            self.assertEqual((result['status'],result['solid']),('bracketed',winner))
            self.assertLessEqual(result['prefix_s'],.002)
            self.assertGreaterEqual(result['upper_s'],.002)
            for budget in range(result['reads']):
                r = evaluate([SECOND,BODY],budget)
                self.assertEqual(r,evaluate([BODY,SECOND],budget))
                self.assertEqual((r['reason'],r['total']),('budget',budget))
                self.assertLessEqual(r['prefix_s'],.002)
                self.assertTrue(r['upper_s']=='' or r['upper_s']>=.002)

    def test_source_identity_and_parity(self):
        for line in (HERE/'inputs.sha256').read_text().splitlines():
            digest, path = line.split()
            self.assertEqual(ref.digest(ROOT/path),digest)
        observed = rows('parity')
        self.assertEqual(len(observed),24)
        for v in observed:
            _,h,_,_ = local(tuple(float(v[k]) for k in 'xyz'),.001)
            self.assertLess(abs(h-float(v['read_m'])),EPS)
        for r in rows('bounds'):
            terms = [e for e in rows('bands') if r['case'].startswith(e['case'])]
            self.assertEqual(len(terms),10)
            self.assertLess(sum(float(e['curvature_per_m']) for e in terms),
                            float(r['curvature_per_m']))
            self.assertLess(float(r['curvature_per_m']),.2)
            self.assertGreater(float(r['axial_lower']),0.)
            self.assertLess(abs(float(r['check_error_m'])),EPS)

    def test_cold_tiers_and_references(self):
        all_rows = rows('results')
        self.assertEqual(TIERS,(20,320,5120))
        self.assertEqual(len(all_rows),27)
        for row in all_rows:
            self.assertEqual(int(row['reads'])+1,int(row['total']))
            self.assertLessEqual(int(row['total']),int(row['budget']))
            if row['budget']=='20' or ('landing' in row['case'] and row['budget']=='320'):
                self.assertEqual((row['status'],row['reason']),('unresolved','budget'))
        for r in rows('comparison'):
            winning, = [v for v in all_rows if v['case']==r['case'] and v['budget']=='5120']
            if r['reference']=='clear':
                self.assertEqual(winning['status'],'clear')
                self.assertEqual(float(winning['prefix_s']),END)
                continue
            self.assertEqual(winning['status'],'bracketed')
            self.assertLessEqual(float(winning['prefix_s']),float(r['lo_s']))
            self.assertGreaterEqual(float(winning['upper_s']),float(r['lo_s']))
            self.assertLessEqual(float(winning['span_us']),GOAL*1e6)
            self.assertLess(float(r['foot_m']),-EPS)
            self.assertGreater(float(r['whole_lower_m']),-.001)
            self.assertLess(float(r['local_upper_m']),.001)
            self.assertEqual((r['T02_time'],r['T02_space']),('False','True'))
            sign = 1 if 'landing' in r['case'] else -1
            self.assertGreater(sign*float(r['patch_at_witness_m']),.00018)
        self.assertGreater(max(float(v['miss_us']) for v in rows('layouts')),151.)

    def test_flat_outcomes(self):
        expected = dict(rest='unresolved',tangent='unresolved',shallow='unresolved',
                        approach='bracketed',separate='clear',graze='clear')
        for row in rows('flat'):
            label = row['case']
            if label in expected:
                self.assertEqual(row['status'],expected[label])
            elif label=='near-known':
                self.assertEqual(row['status'],'unresolved' if row['budget']=='20' else 'clear')
            else:
                self.assertEqual((row['reason'],row['reads']),('domain','0'))


if __name__=='__main__':
    unittest.main()
