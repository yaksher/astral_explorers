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
