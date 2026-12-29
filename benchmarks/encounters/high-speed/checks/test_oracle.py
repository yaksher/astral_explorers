import unittest
from dataclasses import replace
from math import sqrt

from geometry import Box, Solid, gap_bounds, parallel_gap, slab_pass, sphere_pass
from oracle import (GROUND, PAIR, checkpoints, classify, depth, eligibility,
                    parallel_pass, response_test, span_depth, timing)

O,X,Y,Z = (0.,0.,0.),(1.,0.,0.),(0.,1.,0.),(0.,0.,1.)
TANK = Solid(O,1.,1.,3.,Y)


class Geometry(unittest.TestCase):
    def test_clear_ends_hide_thin_hits(self):
        gap,t = slab_pass(-10.,20000.,.01,.001,.001)
        self.assertAlmostEqual(t,.00049945)
        self.assertAlmostEqual(gap,-.011)
        self.assertGreater(abs(-10.+20000.*.001)-.011,0)
        self.assertIsNone(slab_pass(-10.,-20000.,.01,.001,.001)[1])
        gap,t = sphere_pass((-20.,0.,0.),(20000.,0.,0.),1.,.002)
        self.assertAlmostEqual(t,.00095)
        self.assertAlmostEqual(gap,-1.)
        self.assertEqual(classify(depth((gap,gap))),"over-cap")

    def test_async_crossing_and_tangent(self):
        gap,t = sphere_pass((-2.5,7.5,0.),(10.,-10.,0.),.1,1.)
        self.assertAlmostEqual(gap,sqrt(12.5)-.1)
        self.assertIsNone(t)
        for y in (1.00001,1.,.99999):
            gap,t = sphere_pass((-20.,y,0.),(20000.,0.,0.),1.,.002)
            self.assertAlmostEqual(gap,y-1.)
            self.assertEqual(t is None,y>=1.)

    def test_offset_transit(self):
        b = replace(TANK,center=(40.,2.99,1.2))
        g,(l,r) = parallel_pass(TANK,b,(-8000.,0.,0.),1/60)
        self.assertAlmostEqual(g,-.01)
        self.assertAlmostEqual(l,(40.-1.6)/8000.)
        self.assertEqual(timing((40.-1.6)/8000.,l,r,8000.),"within")
        self.assertIsNone(parallel_pass(TANK,replace(b,center=(40.,3.005,0.)),
                                        (-8000.,0.,0.),1/60)[1])
        with self.assertRaises(ValueError):
            parallel_pass(TANK,replace(b,axis=Z),(-8000.,0.,0.),1/60)

    def test_cap_taper_and_reversed_axis(self):
        cone = Solid(O,1.,0.,2.,Y)
        point = Solid((.6,0,0),.05,.05,0.,Y)
        self.assertAlmostEqual(parallel_gap(cone,point),.1/sqrt(1.25)-.05)
        cap = replace(cone,center=(0.,1.92,0.),axis=(0.,-1.,0.))
        self.assertAlmostEqual(parallel_gap(cone,cap),-.08/sqrt(5.))
        self.assertAlmostEqual(parallel_gap(cap,cone),parallel_gap(cone,cap))
        self.assertAlmostEqual(cone.plane_gap((0.,-1.,0.),Y),0.)
        self.assertAlmostEqual(cone.plane_gap((0.,-.99,0.),Y),-.01)

    def test_skew_bounds_and_box(self):
        b = replace(TANK,center=(1.75,0,0),axis=X)
        wide = gap_bounds(TANK,b)
        self.assertEqual(classify(depth(wide)),"unknown")
        l,h = gap_bounds(TANK,b,budget=128)
        self.assertTrue(l<=-.75<=h)
        self.assertLess(h-l,1e-6)
        box = Box(O,(X,Y,Z))
        self.assertAlmostEqual(gap_bounds(box,replace(box,center=(0,1.95,0)))[0],-.05)
        l,h = gap_bounds(box,replace(TANK,center=(0,2.49,0)),budget=128)
        self.assertAlmostEqual(l,-.01)
        self.assertAlmostEqual(h,-.01,places=5)


class Coverage(unittest.TestCase):
    def test_travel_and_unknown_interior(self):
        edge = .5,.5
        self.assertEqual(span_depth(edge,edge,1.5), (0.,.25))
        self.assertIsNone(span_depth(edge,edge,None))
        self.assertIsNone(span_depth(edge,edge,1.,continuous=False))
        with self.assertRaises(ValueError):
            span_depth(edge,(1.,1.),.2)
        self.assertEqual(classify(span_depth(edge,edge,1.8)),"unknown")

    def test_no_silent_late_substitution(self):
        t = .001
        samples = {t:0., t+1/60:None, t+1/60+.00001:0.}
        status = [s for _,_,s,_ in checkpoints(t,max(samples),samples)]
        self.assertEqual(status,["observed","unsampled","incomplete","unreached","unreached"])
        self.assertFalse(list(checkpoints(None,0.,{})))

    def test_fracture_and_deletion(self):
        before = {"a":0,"b":0,"c":1}
        after = {"a":0,"b":2,"c":1}
        self.assertEqual(eligibility("a","b",before,before),"welded")
        self.assertEqual(eligibility("a","b",after,before),"released")
        self.assertEqual(eligibility("b","c",after,before),"external")
        del after["b"]
        self.assertEqual(eligibility("a","b",after,before),"unknown")

    def test_two_chronology_gates(self):
        self.assertEqual(timing(.001,.001,.0010001,8000.),"within")
        self.assertEqual(timing(.001,.001,.0010001,16000.),"outside")
        self.assertEqual(timing(.001,.001,.0010011,1.),"outside")
        self.assertEqual(timing(.001,None,.0010011,1.),"unknown")

    def test_reject_missed_and_invented_hits(self):
        gap,t = slab_pass(-10.,20000.,.01,.001,.001)
        self.assertEqual(response_test(gap,t,None,20000.),"missed")
        self.assertEqual(response_test(gap,t,t+100e-9,20000.),"outside")
        self.assertEqual(response_test(.005,None,t,8000.),"spurious")
        self.assertEqual(response_test(.005,None,None,8000.),"clear")

    def test_unchanged_limits(self):
        for d,grade in ((.1,"target"),(.100001,"temporary"),(.3,"temporary"),(.300001,"over-cap")):
            self.assertEqual(classify((d,d)),grade)
        for tol in (GROUND,PAIR):
            self.assertEqual(classify((tol,tol),tol),"within")
            self.assertEqual(classify((tol*2,tol*2),tol),"outside")
            self.assertEqual(classify((0.,tol*2),tol),"unknown")
        with self.assertRaises(ValueError):
            depth((float('nan'),0.))


if __name__ == "__main__":
    unittest.main()
