"""Basic checks for the separate static overlap calculation."""
import unittest
from depth import bracket

class Bounds(unittest.TestCase):
    def test_cylinder_wall_and_cap(self):
        s=((0.,0.,0.),(0.,1.,0.),2.,1.,1.)
        for depth in [0.00005,0.000050065,0.000049996]:
            for axis,pair,hint in [(0,2.,(1.,.00001,0.)),(1,4.,(0.,1.,.02)),(2,2.,(.01,0.,1.))]:
                offset = [0.,0.,0.]
                offset[axis]=pair-depth
                lo,hi=bracket(s,s,offset,hint)
                self.assertLessEqual(lo, depth+1e-13)
                self.assertGreaterEqual(hi, depth-1e-13)
                self.assertLessEqual(hi-lo,1e-11)

    def test_separation(self):
        s=((0.,0.,0.),(0.,1.,0.),2.,1.,1.)
        self.assertLess(bracket(s,s,(2.0001,0.,0.),(1.,0.,0.))[1],0.)

if __name__=='__main__':
    unittest.main()
