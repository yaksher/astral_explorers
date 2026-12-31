"""Regression witnesses against the unmodified dry 457 trajectory."""
import unittest

from measure import HERE, bound, check_socket, movement, pair, read, reduce


class Attachment(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.cases=read(HERE/'results')
        cls.data=reduce(cls.cases)

    def test_first_crossing(self):
        for speed,seq in [(250,'23'),(500,'20')]:
            [cross]=[r for r in self.data['crossing'] if r['speed']==speed]
            self.assertEqual(cross['seq'],seq)
            self.assertLessEqual(cross['confirmed_s']-cross['from_s'],1.00001e-6)
            self.assertGreater(cross['lower_m'],.300)
            self.assertLess(cross['confirmed_s'],float(cross['native_break_s']))
            [step]=[r for r in self.data['native'] if r['seq']==seq and r['speed']==speed]
            self.assertLess(step['depth0_m'],.300)
            self.assertGreater(step['lower_m'],.300)
            self.assertEqual(step['opened'],'false')
            self.assertEqual(step['failed'],'2 1')
            self.assertEqual(step['bed_shift_m'],0.)

    def test_interval_clone_stops(self):
        def local(v,q):
            return [r for r in self.data['grids'] if r['speed']==v and r['seq']==q]
        for speed,q in [(250,'23'),(500,'20')]:
            native,*fine=local(speed,q)
            for r in fine:
                self.assertEqual(r['failures'],'2 1')
                self.assertEqual(r['joint'],'11')
                self.assertLess(float(r['elapsed_s']),float(native['elapsed_s']))
                self.assertLess(r['upper_m'],.300)
        for speed,q in [(250,'103'),(500,'61')]:
            native,half,quarter=local(speed,q)
            for r in [native,half,quarter]:
                self.assertEqual(r['joint'],r['failures'])
                self.assertGreater(r['start_m'],.45)
            if speed==250:
                self.assertGreater(half['lower_m']-quarter['upper_m'],.014)
            else:
                self.assertEqual(half['elapsed_s'],quarter['elapsed_s'])
                self.assertLess(quarter['upper_m']-half['lower_m'],.001)

    def test_cuts_and_response(self):
        for row in self.data['release']:
            self.assertLess(row['transfer_m'],1e-9)
            self.assertEqual(row['solve_m'],0)
            self.assertLess(row['solve_error_Ns'],1e-6)
            self.assertLess(row['bells_upper_m'],-.16)
            self.assertGreater(float(row['depth_m']),.52)
        # A real pose edit and a reset reference must not pass as unchanged.
        old=self.cases['250']['shapes']['109']
        new=self.cases['250']['shapes']['110'].copy()
        new[1]=dict(new[1],center='12 6371011 0')
        self.assertGreater(movement(old,new),.4)
        with self.assertRaises(AssertionError):
            check_socket(dict(self.cases['250']['audit'][0],reseated='true'))

    def test_distinct_reentry(self):
        case=self.cases['500']
        floor=case['later']
        a,b=pair(case,'459')
        self.assertEqual(floor['applied'],b['center'])
        self.assertEqual(floor['time'],case['clock']['459']['time'])
        self.assertLess(bound((a,dict(b,center=floor['before'])))[1],-.190)
        self.assertGreater(bound((a,b),128)[0],.589)
        for v,seq in [(250,'139'),(500,'123')]:
            timeline=[r for r in self.data['timeline'] if r['speed']==v]
            peak=max(timeline,key=lambda r:r['upper_m'])
            self.assertEqual(peak['seq'],seq)
            self.assertGreater(peak['lower_m'],.64)
            self.assertLess(timeline[-1]['upper_m'],0.)


if __name__=='__main__':
    unittest.main()
