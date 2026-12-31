"""Reject a fabricated warm start, clipped tick, stale snapshot or changed impulse."""
import copy
import unittest
import audit as u


class Reject(unittest.TestCase):
    data=u.t.read(u.ROOT)
    key=next(k for k in data if k[0]=='center' and k[-1]=='stock')

    def reject(self,stream,index,field,value):
        v=copy.deepcopy(self.data[self.key])
        v[stream][index][field]=value
        with self.assertRaises(AssertionError):
            u.history(self.key,v)

    def test_geometry(self):
        self.assertTrue(97.71e-6<u.gap(u.DT)<97.72e-6)
        self.assertTrue(160.01e-6<u.first()-u.DT<160.02e-6)

    def test_cold(self):
        self.reject('poses',2,'nay',0.)
        self.reject('poses',2,'dx',2*u.c.H+100e-6)

    def test_tick(self):
        self.reject('work',0,'time',u.DT+.00025)
        self.reject('poses',1,'phase','publish')

    def test_save(self):
        self.reject('parity',0,'paused_bytes',0.)
        self.reject('parity',0,'clear_save',0.)

    def test_event(self):
        self.reject('events',0,'jx',0.)
        self.reject('events',0,'index',1.)


if __name__=='__main__':
    unittest.main()
