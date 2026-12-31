"""Negative controls for the portable audit, no new game runs."""
import copy
import unittest
import check


class Reject(unittest.TestCase):
    data=check.read(check.ROOT)

    def reject(self,name,arm,stream,index,field,value):
        k=next(k for k in self.data if k[0]==name and k[-1]==arm)
        v=copy.deepcopy(self.data[k])
        v[stream][index][field]=value
        with self.assertRaises(AssertionError):
            check.inspect(k,v,self.data[k[:-1]+('stock',)])

    def test_early(self):
        self.reject('center','trial','proof',0,'hi',.0001599)

    def test_lost_work(self):
        self.reject('toward','trial','work',0,'casts',4)
        self.reject('center','changed','proof',0,'prefixes',0)

    def test_fallback(self):
        self.reject('center','veto','parity',0,'stock_bytes',0)
        self.reject('center','invalid','poses',2,'dx',1.)
        self.reject('reverse','trial','work',0,'bytes',0)

    def test_later_event(self):
        self.reject('third','trial','events',2,'j',1)

    def test_impulse(self):
        self.reject('flush','trial','points',1,'loss',0)

    def test_clock(self):
        self.reject('center','trial','poses',-1,'time',.049)


if __name__=='__main__':
    unittest.main()
