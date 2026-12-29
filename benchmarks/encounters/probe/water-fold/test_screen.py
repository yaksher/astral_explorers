import csv
import math
from types import SimpleNamespace as Type
import unittest

from screen import HERE, cap, estimate, ordered, blocked, window_reject, variation


def steps(volumes):
    # At 40 m/s the old crossing interval is 1 ms. The synthetic posed
    # support is 10 m/s, for 4 ms. A target truncates the last interval.
    rows=[]
    for k,vol in enumerate(volumes):
        target=len(volumes)*.001-.00025
        end=min((k+1)*.001,target)
        rows.append(cap.Y(*([0]*len(cap.Y._fields)))._replace(
            start=k*.001,end=end,until=end,thermal=end,path=end,before=end,
            target=target,volume=vol,rate=0,disks=1,speed=40,tight=10,
            kind=1,primary=1/60,cap=1/60,feed=math.inf,abl=math.inf,air=math.inf,
            turn=math.inf,contact=math.inf,travel=math.inf,accepted=math.inf))
    return rows


class Screen(unittest.TestCase):
    def test_thresholds(self):
        self.assertAlmostEqual(variation(95,100),.05)
        self.assertGreater(variation(95,100,True),.05)
        rows=steps([100,96,92.16])
        self.assertEqual(estimate(rows,stock=True),0)
        self.assertEqual(estimate(rows,.05),2)
        self.assertEqual(estimate(rows,.05,whole=True),1)
        self.assertEqual(estimate(rows,.02),0)
        with self.assertRaises(ValueError):
            variation(0,0)

    def test_breaks(self):
        self.assertEqual(estimate(steps([0,0])),1)
        for volumes in ([0,1],[1,0],[-1,0]):
            self.assertEqual(estimate(steps(volumes)),0)
        a,b=steps([1,1])
        for fields in [dict(first=1),dict(last=2),dict(thermal=.0009),dict(accepted=.0005),
                       dict(disks=0),dict(rate=250),dict(turn=.001),dict(speed=40,tight=40)]:
            self.assertEqual(estimate([a._replace(**fields),b]),0)

    def test_job_flags(self):
        slot=Type(parts=1,flags=320,linked=0)
        j=Type(flags=320,reached=1,requested=1,ground=0,reason=0,replans=0,
               shortened=0,material=0,onset=0,initial=0)
        self.assertIsNone(blocked(slot,j))
        for flag in (1,2,4,8,16,128,512):
            slot.flags=320|flag
            self.assertIsNotNone(blocked(slot,j))
        slot.flags=320
        self.assertIsNone(window_reject(slot,j,steps([1,1])))
        j.onset=1
        self.assertEqual(window_reject(slot,j,steps([1,1])),'onset')
        j.onset=0
        j.flags=256
        self.assertEqual(window_reject(slot,j,steps([1,1])),'forming_ended')

    def test_join(self):
        # Slot 1 reports first, slot 2 wins, and the 3-unit lag on the
        # winning report still applies after a predecessor gets cheaper.
        jobs={3:Type(worker=1,claim=0,begin=1,end=11),
              2:Type(worker=1,claim=13,begin=14,end=30),
              1:Type(worker=2,claim=15,begin=16,end=23)}
        p=Type(jobs=jobs,order=[3,2,1],dur={3:10,2:16,1:7},start=0,end=33,
               lanes={1:[3,2],2:[1]},signals={2:33,1:25},first=Type(slot=1),
               stop=2,e=Type(finish=39),tail=4,post=2)
        self.assertEqual(ordered(p,{}),0)
        self.assertEqual(ordered(p,{3:10}),8)
        p.stop=1
        with self.assertRaises(ValueError):
            ordered(p,{})
        with self.assertRaises(ValueError):
            ordered(p,{0:1})

    def test_decision(self):
        with (HERE/'screen.csv').open() as f:
            rows=list(csv.DictReader(f))
        self.assertEqual(len(rows),24)
        focus=[r for r in rows if r['case']=='500' and r['tick']=='32']
        self.assertEqual([int(r['v5']) for r in focus],[928799,928540,890926])
        for r in focus:
            self.assertLess(int(r['missing_upper']),1_000_000)
            self.assertEqual(int(r['dry_removed'])+int(r['wet5_removed']),int(r['v5_removed']))
        for r in rows:
            if r['case']=='250':
                self.assertEqual(int(r['v5']),0)
                if r['tick'] in ('45','47'):
                    self.assertEqual(int(r['probes']),0)


if __name__=='__main__':
    unittest.main()
