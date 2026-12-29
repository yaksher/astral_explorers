"""Offline negative controls, including aliasing and missing time."""
from math import dist, hypot
from pathlib import Path
import unittest

from controls import records
from geometry import Solid
from review import identity, independent_site, same_pose, POSE
from spans import overlap
from support import footprint

HERE = Path(__file__).resolve().parent


def ball(x):
    return Solid((x,0.,0.),.01,.01,0.,(0.,0.,1.))


def travel(x,y,a=0.,b=1.):
    return (a,b), (ball(x),ball(y)), abs(y-x)/(b-a)


class Controls(unittest.TestCase):
    def test_thin_transit(self):
        passed = list(overlap([travel(-20.,20.)],[travel(0.,0.)],0.,1.))
        self.assertLess(passed[0][2],0.)  # two separated endpoints cannot pass the bound

    def test_no_missing_tail(self):
        with self.assertRaises(ValueError):
            list(overlap([travel(-20.,20.,0.,.75)],[travel(0.,0.)],0.,1.))

    def test_mixed_cadence(self):
        a = [travel(1.,1.1,0.,.5),travel(1.1,1.2,.5,1.)]
        b = [travel(4.,4.3,0.,.7),travel(4.3,4.,.7,1.)]
        intervals = list(overlap(a,b,0.,1.))
        self.assertEqual([r[1] for r in intervals], [.5,.7,1.])
        self.assertTrue(all(r[2]>0 for r in intervals))

    def test_witness_location(self):
        s = Solid((0.,0.,0.),1.,.1,2.,(0.,0.,1.))
        independent_site(dict(x='1',y='0',z='-1'),s)
        with self.assertRaises(ValueError):
            independent_site(dict(x='1',y='0',z='1'),s)

    def test_repeated_section(self):
        r = dict(owner='0',part='2-Fore',mass='125',source_id='2',index='1',scope='world')
        with self.assertRaises(ValueError):
            identity([(r,dict(mass='125'),None), (dict(r,owner='1'),dict(mass='125'),None)])

    def test_missing_half(self):
        r = dict(owner='0',part='1-Whole',mass='800',source_id='1',index='0',scope='world')
        with self.assertRaises(ValueError):
            identity([(x,dict(mass='800'),None) for x in (r,dict(r,index='1'))])

    def test_fixed_edit(self):
        pose = dict.fromkeys([*POSE,'end_s','step'],'1')
        before = [(pose,{},None)]
        same_pose(before,[(dict(pose,step='2'),{},None)])
        for k in ('end_s','index','owner','radius','x','az','part'):
            with self.assertRaises(ValueError):
                same_pose(before,[(dict(pose,**{k:'2'}),{},None)])

    def test_support_chord(self):
        for center in ((1.7e6,0.,0.),(0.,0.,6.4e6),(2e6,3e6,4e6)):
            for p in footprint(center, 7.5, 2.45):
                self.assertAlmostEqual(hypot(*p),hypot(*center),places=7)
                self.assertAlmostEqual(dist(center,p),7.5*2.45,places=7)

    def test_pinned_stock(self):
        rows = {r['case']:r for r in records(HERE/'stock/summary.csv')}
        self.assertEqual(len(rows),8)
        self.assertEqual(sum(int(r['poses']) for r in rows.values()),117763)
        self.assertEqual(sum(int(r['ticks']) for r in rows.values()),147)
        self.assertAlmostEqual(float(rows['ground-normal']['min_radial_m']),-.210795816,places=8)
        self.assertAlmostEqual(float(rows['ground-normal']['full_m']),-.210996480,places=8)
        self.assertAlmostEqual(float(rows['ground-oblique']['patch_m']),-.130472620,places=8)
        checks = [r for r in records(HERE/'stock/recovery.csv') if r['tick']=='2']
        self.assertEqual(sum(r['status']=='conditional' for r in checks),20)
        self.assertEqual({r['case'] for r in checks if r['status']=='open'},
                         {'ground-slow','ground-landing'})

    def test_uninterrupted_pairs_have_both_views(self):
        from bounds import deadline
        p = dict(x='0',y='0',z='0',ax='1',ay='0',az='0',length='1',radius='.3',top='.2',
                 owner='0',source_id='1',part='1-Whole',mass='800',index='0',step='8',end_s='0')
        q = dict(p,step='9',start_s='0',end_s='1',stage='motion')
        f = {prefix+k:'0' for prefix in ('','w','v','drift_','turn_') for k in 'xyz'}
        f.update(frozen='true',selected='1',full='0',substrate='1')
        def cast(row):
            return deadline({('0','0'):((p,f),(q,row))}, .5, 2, (0.,0.,0.), 0.)
        self.assertEqual([site['bed'] for site in cast(f)], ['0','1'])
        with self.assertRaises(ValueError):
            cast(dict(f,full='3'))
        with self.assertRaises(ValueError):
            cast(dict(f,frozen='false'))
        q['start_s']='0.1'
        with self.assertRaises(ValueError):
            cast(f)

    def test_covering_radius(self):
        from ground_intervals import radius
        from math import cos, pi, sin
        s = Solid((0.,0.,0.), .625,.22,2.,(1.,0.,0.))
        for side in (False, True):
            for i in range(201):
                u = i/200
                ring = (0.,.02,.125,.25,.375,.5,.625,.75,.875,.98,1.) if side else (0.,.25,.5,.875,.98,1.)
                v = min(ring,key=lambda x: abs(u-x))
                r = s.base + u*(s.top-s.base) if side else u*s.base
                q = s.base + v*(s.top-s.base) if side else v*s.base
                self.assertLessEqual(dist((s.length*u*side,r,0),
                                          (s.length*v*side,q*cos(pi/33),q*sin(pi/33))), radius(s))

    def test_two_endpoint_lens(self):
        from lens import lens
        p, q = (0.,0.,0.), (3.,0.,0.)
        c, d = lens(p,q,.5,5.,1.)
        self.assertEqual(c,(1.5,0.,0.))
        self.assertEqual(d,2.)
        self.assertEqual(dist(c,(1.5,2.,0.)),d)
        self.assertEqual(lens(p,q,.25,3.,1.), ((.75,0.,0.),0.))
        with self.assertRaises(ValueError):
            lens(p,q,.5,2.,1.)

    def test_refinement(self):
        rows = {(r['arm'],r['step']):r for r in records(HERE/'rims.csv')}
        for step in ('908','995','3310'):
            self.assertGreater(float(rows['refit',step]['lower_m']),.00018)
        for step in ('911','996','3312'):
            row = rows['refit',step]
            self.assertLess(float(row['rim_local_m']),0.)
            self.assertGreater(float(row['patch_m']),0.)
        self.assertLess(float(rows['wall','912']['rim_local_m']),-.0006)
        self.assertLess(abs(float(rows['refit','912']['rim_local_m'])),1e-7)

    def test_shifted_deadlines(self):
        cases = list(records(HERE/'refit-extras/recovery.csv'))
        opened = [row for row in cases if row['status'] != 'conditional']
        self.assertEqual([(r['case'],r['part'],r['tick']) for r in opened], [('n-plus','2-Aft','2')])
        for arm in ('stock','refit','extras','refit-extras'):
            for row in records(HERE/arm/'lens.csv'):
                self.assertGreater(float(row['lower_m']),.005)
        self.assertEqual((HERE/'stock/unresolved.csv').read_bytes(), (HERE/'refit/unresolved.csv').read_bytes())

    def test_external_footprint(self):
        def rises(arm):
            return [float(row['max_rise_m']) for row in records(HERE/arm/'support.csv')
                    if float(row['radial_ratio']) >= 1.75]
        self.assertEqual(max(rises('stock')),0.)
        self.assertGreater(max(rises('blanket')),.14)

    def test_captured_arm_identity(self):
        from controls import digest
        linked = {r['case']: r for r in records(HERE/'prior.csv')}
        self.assertEqual(len(linked),18)
        self.assertEqual(sum(int(r['files']) for r in linked.values()),408)
        self.assertEqual(sum(int(r['publications']) for r in linked.values()),186)
        for base, trial, changed in [('stock','refit',{'ground-normal'}),
                                     ('extras','refit-extras',{'n-minus','n-plus','n-late','groove','steep'})]:
            def table(arm):
                return {r['case']: r for r in records(HERE/arm/'summary.csv')}
            old, new = table(base), table(trial)
            self.assertEqual(set(old),set(new))
            for case in old:
                for key in ('ticks','truncated','reached_s','free_hi_s','free_lo_s','response_s','first_check'):
                    self.assertEqual(old[case][key],new[case][key])
                self.assertEqual(linked[case]['pin_table'],digest(HERE/trial/'inputs.csv'))
            def pins(arm):
                return {(r['case'],r['file']): r['sha256'] for r in records(HERE/arm/'inputs.csv')}
            x, y = pins(base), pins(trial)
            self.assertEqual({case for case,k in x.keys() | y.keys()
                              if x.get((case,k)) != y.get((case,k))},changed)
            self.assertEqual((HERE/base/'unresolved.csv').read_bytes(), (HERE/trial/'unresolved.csv').read_bytes())

    def test_all_sweep_outcomes_counted(self):
        for arm in ('stock','refit','wall','blanket','extras','refit-extras'):
            for row in records(HERE/arm/'sweep.csv'):
                self.assertEqual(sum(int(row[k]) for k in ('clear','below_300mm','open')),int(row['views']))
                views = 2 if row['case'] == 'groove' else 1
                self.assertEqual((int(row['spans'])-int(row['unknown']))*views,int(row['views']))
