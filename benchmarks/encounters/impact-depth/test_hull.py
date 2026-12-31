"""Independent fixtures for the analysis of accepted Saturn V states."""
import unittest
import struct
from math import pi, cos, hypot, ulp

from bed import R, direct, fixed
from hull import bounds, mul, sub


def at(shape, x=0, y=0, z=0):
    return dict(shape=shape, center=f'{x} {y+6371000} {z}')


CYL = 'taper 0 0 0 0 1 0 2 1 1'
BOX = 'box 0 0 0 1 0 0 0 1 0 0 0 1 2 0.5 1'
FRUSTUM = 'taper 0 0 0 0 1 0 2 2 1'


class Bounds(unittest.TestCase):
    def check(self, a, b, expected):
        for x, y in [(a, b), (b, a)]:
            lo, hi, normal = bounds(x, y)
            self.assertLessEqual(lo, expected+ulp(6371000.))
            self.assertGreaterEqual(hi, expected-ulp(6371000.))
            self.assertLessEqual(hi-lo, 4*(1-cos(pi/64))+1e-10)
            self.assertAlmostEqual(hypot(*normal), 1.)

    def test_direction_and_containment(self):
        self.check(at(BOX), at(BOX, 1.2), 1.)
        self.check(at(CYL), at(CYL, 0, 3.9), 0.1)
        self.check(at(BOX), at(CYL, 0, 2.7), -0.2)
        self.check(at(CYL), at(CYL, 0, 0, 0.5), 1.5)
        self.check(at(FRUSTUM), at(FRUSTUM, 0, 4), 0.)

    def test_skew_axes(self):
        x = at(CYL)
        y = at('taper 0 0 0 1 0 0 3 1 1', 0, 0, -1.75)
        self.check(x, y, 0.25)
        self.assertLess(hypot(*sub(bounds(x, y)[2], mul(bounds(y, x)[2], -1))), 1e-9)

    def test_corner(self):
        # A corner reaches the cone side halfway up the axis.
        self.check(at(FRUSTUM), at(BOX, 3.5, 0.5), 0.)
        self.check(at(FRUSTUM), at(BOX, 3.5-0.2, 0.5), 0.2/hypot(1, 0.25))

    def test_diagonal_gap(self):
        # SAT on the face normals alone proves separation but does not
        # measure the distance between the two closest box corners.
        inner, plane, _ = bounds(at(BOX), at(BOX,5,2,3))
        self.assertAlmostEqual(inner,-1.)
        self.assertAlmostEqual(plane,-3**.5)

    def test_ground_profiles(self):
        site = (0.,R,0.)
        self.assertAlmostEqual(fixed((R,0.,0.),86164.0905/4)[1],R)
        start = (-1.,(R*R-1)**.5,0.)
        end = (1.,start[1],0.)
        bowl = struct.pack('<B5dB',0,*site,2.,.4,1)
        trench = struct.pack('<B5dB3d',0,*start,1.,.15,2,*end)
        journal = b'TER\x07'+struct.pack('<I',3)+bowl+trench+trench
        self.assertAlmostEqual(direct(site,[(site,2.,.4)],journal.hex()),-.55)
        with self.assertRaises(AssertionError):
            direct(site,[],journal.hex())


if __name__ == '__main__':
    unittest.main()
