"""Small independent algebra, lifecycle and lane regression checks."""
import csv
from itertools import product
import math
from types import SimpleNamespace as NS
import unittest

from analyze import HERE, Y, INF, pre, span, packed, compress, ordered, same, eligible


def dot(a,b):
    return sum(x*y for x,y in zip(a,b))


def cross(a,b):
    return tuple(a[i-2]*b[i-1]-a[i-1]*b[i-2] for i in range(3))


def add(*v):
    return tuple(map(sum,zip(*v)))


def mul(v,s):
    return tuple(x*s for x in v)


class Water(unittest.TestCase):
    def test_pose(self):
        # Posed right-handed axes, unequal end radii, offset COM and nonzero translation.
        n=(0,.6,.8)
        spin=(1,-3,4)
        v=(3,-1,2)
        u=(.8,.6,0)
        axis=(-.6,.8,0)
        w=cross(axis,u)
        arm=(2,-.9,1.3)
        k=cross(n,spin)
        def direct(r):
            return abs(dot(n,add(v,cross(spin,r))))
        def linear(r):
            return dot(v,n)+dot(k,r)
        self.assertAlmostEqual(direct(arm),abs(linear(arm)))
        self.assertNotAlmostEqual(direct(arm),abs(dot(v,n)-dot(k,arm)))
        half=[mul(u,2),mul(axis,.5),mul(w,.3)]
        corners=[add(arm,*(mul(x,a) for x,a in zip(half,signs)))
                 for signs in product([-1,1],repeat=3)]
        self.assertAlmostEqual(max(map(direct,corners)),abs(linear(arm))+sum(abs(dot(k,h)) for h in half))
        for a,b in [(3,.2),(.2,3),(.3,0)]:
            ends=[(add(arm,mul(axis,-.5)),a),(add(arm,mul(axis,.5)),b)]
            exact=max(abs(linear(r))+radius*math.hypot(dot(k,u),dot(k,w)) for r,radius in ends)
            brute=max(direct(add(r,mul(u,radius*math.cos(t)),mul(w,radius*math.sin(t))))
                      for r,radius in ends for t in [2*math.pi*i/4096 for i in range(4096)])
            self.assertAlmostEqual(brute,exact,places=5)

    def test_caps(self):
        s=Y(*([0]*len(Y._fields)))._replace(start=0,target=.001,primary=1/60,kind=1,cap=1/60,
            abl=INF,feed=INF,air=INF,speed=40,rate=0,turn=INF,travel=INF,contact=INF,
            end=.001,until=.001,thermal=.001,accepted=INF)
        self.assertEqual(pre(s)[1],'cross+target')
        self.assertFalse(eligible(s)) # sphere-only or no cells
        self.assertEqual(pre(s._replace(volume=-1))[1],'target')
        self.assertEqual(pre(s._replace(rate=500))[1],'damping')
        self.assertEqual(pre(s._replace(speed=0,target=.01))[1],'hz240')
        self.assertEqual(span(s._replace(turn=.0001)),.0001)
        a=s._replace(disks=1,target=.002)
        b=a._replace(start=.001,end=.002,until=.002,thermal=.002,speed=0)
        self.assertEqual(packed([a,b]),1)
        for interrupted in (a._replace(last=1),a._replace(thermal=.0009),
                            a._replace(accepted=.0002,before=.001),a._replace(boxes=0,disks=0)):
            self.assertEqual(packed([interrupted,b]),0)
        self.assertEqual(packed([a,b._replace(volume=.001)]),0)

    def test_lane(self):
        j={2:NS(worker=1,claim=0,end=10),1:NS(worker=2,claim=1,end=21),
           0:NS(worker=1,claim=12,end=22)}
        p=NS(lanes={1:[2,0],2:[1]},signals={0:25},start=0,end=25,
             first=NS(slot=0),dur={2:10,1:20,0:10},jobs=j,order=[2,1,0])
        # Earlier work, two units of gap, a three-unit report and another worker.
        self.assertEqual(compress(p,{2:8}),4)
        self.assertEqual(ordered(p,{2:8}),4)
        self.assertEqual(compress(p,{1:12}),0)
        with self.assertRaises(ValueError):
            compress(p,{3:10})
        with self.assertRaises(ValueError):
            same({1:p},{})

    def test_records(self):
        with (HERE/'lanes.csv').open() as stream:
            data=list(csv.DictReader(stream))
        self.assertEqual(len(data),24)
        for r in data:
            if (r['case'],r['tick'])==('500','32'):
                self.assertTrue(0<int(r['ordered_passive'])<=int(r['passive'])<100000)
                self.assertLess(int(r['passive_all']),150000)
                self.assertGreater(int(r['single']),1000000)
            if r['case']=='250' and r['tick'] in ('45','47'):
                self.assertEqual((r['batches'],r['instant']),('0','0'))


if __name__=='__main__':
    unittest.main()
