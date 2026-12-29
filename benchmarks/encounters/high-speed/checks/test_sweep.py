import unittest
from dataclasses import replace

from geometry import Box, Solid
from sweep import transit


class Translation(unittest.TestCase):
    def test_moving_box_round(self):
        a = Box((0.,0.,0.),((.001,0.,0.),(0.,1.,0.),(0.,0.,1.)))
        b = Solid((-10.,0.,0.),.01,.01,0.,(0.,1.,0.))
        v = (20000.,0.,0.)
        t = transit(a,b,v,.001)
        self.assertLessEqual(t.earliest,.00049945)
        self.assertGreaterEqual(t.latest,.00049945)
        self.assertLess(t.latest-t.earliest,1e-8)
        self.assertIsNone(transit(a,replace(b,center=(-10.,1.015,0.)),v,.001).earliest)
        exhausted = transit(a,b,v,.001,limit=0)
        self.assertIsNotNone(exhausted.earliest)
        self.assertIsNone(exhausted.latest)

    def test_reversed_pair(self):
        a = Solid((0.,0.,0.),1.,1.,2.,(0.,1.,0.))
        b = Solid((150.,0.,0.),1.,1.,2.,(0.,0.,1.))
        t = transit(a,b,(-8000.,0.,0.),1/30)
        self.assertLessEqual(t.earliest,148./8000.)
        self.assertGreaterEqual(t.latest,148./8000.)
        self.assertLess(t.latest-t.earliest,1e-8)
        self.assertEqual(t,transit(b,a,(8000.,0.,0.),1/30))
