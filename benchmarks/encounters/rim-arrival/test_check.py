"""Positive-clearance and corrupted-trace regressions."""
import copy
import unittest

import check as a


class Arrival(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.table=a.histories(a.ROOT)
        cls.key=('center','0','1','0','0.0001',str(a.c.TICK),'split','arrival')

    def test_shift_reverses_decision(self):
        self.assertLess(a.expected(-a.OFF,761.6015928983693)[0],0)
        self.assertGreater(a.expected(a.OFF,761.6015928983693)[0],a.OFF)

    def test_seed_not_contact(self):
        bad=copy.deepcopy(self.table[self.key])
        p,=bad['proof']
        self.assertLess(p['seed_depth'],0)
        p['hi_s']=p['seed_s']
        with self.assertRaises(AssertionError):
            a.inspect(self.key,bad)

    def test_wrong_receiver_arm(self):
        bad=copy.deepcopy(self.table[self.key])
        bad['points'][1]['by']+=1e-7
        with self.assertRaises(AssertionError):
            a.inspect(self.key,bad)

    def test_unreported_retry(self):
        bad=copy.deepcopy(self.table[self.key])
        bad['work'][1]['retries']=1
        with self.assertRaises(AssertionError):
            a.inspect(self.key,bad)

    def test_rejected_direct_depth(self):
        key=('reverse',)+self.key[1:6]+('direct','arrival')
        p=next(x for x in self.table[key]['poses'] if x['phase']=='publish')
        self.assertLess(a.c.geometry(p)[0],a.c.POSE)
        self.assertGreater(a.finite(p)[0],a.c.POSE)


if __name__=='__main__':
    unittest.main()
