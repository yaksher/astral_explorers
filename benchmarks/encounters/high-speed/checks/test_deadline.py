"""Control cases for the two-tick interval bound."""
import unittest
from pathlib import Path
from types import SimpleNamespace

from deadline.check import axis_floors, calculate, endpoints, envelope, tank_floor
from deadline.evidence import loaded

ROOT = Path(__file__).resolve().parent


class DeadlineTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rows = loaded(ROOT/'deadline/motion.csv.gz')
        cls.poses = loaded(ROOT/'deadline/poses.csv.gz')

    def test_retained_population(self):
        result = {r['case']:r for r in calculate(ROOT/'split-v2',ROOT/'deadline')}
        self.assertEqual(len(result),12)
        self.assertTrue(all(r['min_gap_m']>0 for r in result.values()))
        preset = result['pair-preset']
        self.assertEqual(preset['pairs'],686)
        self.assertAlmostEqual(preset['min_x_gap_m'],.05188749666,places=9)
        self.assertLess(preset['start_s'],preset['response_plus_2_s'])
        self.assertLess(preset['deadline_s'],preset['end_s'])

    def test_hidden_crossing_and_common_motion(self):
        i,j = ('0','0'),('1','0')
        start = {i:SimpleNamespace(label='a',shape=SimpleNamespace(center=(-5,0,0))),j:SimpleNamespace(label='b',shape=SimpleNamespace(center=(5,0,0)))}
        def body(x,v):
            return [(x-.01,x+.01,v),(-1.,1.,0.),(-1.,1.,0.)],.0001
        def floor(speed):
            return axis_floors({i:body(-5,10000),j:body(5,speed)},start,.001)[0][0]
        self.assertLess(floor(-10000),0.)  # swaps sides with both endpoints clear
        self.assertAlmostEqual(floor(10000),9.9798)

    def test_missing_or_remapped_piece(self):
        rr = self.poses['pair-preset']
        with self.assertRaises(ValueError):
            endpoints(rr[:-1],52)
        with self.assertRaises(ValueError):
            endpoints([dict(rr[0],source_id='replacement'),*rr[1:]],52)

    def test_unmodelled_jumps_and_rate_changes(self):
        case = 'pair-preset'
        r = next(p for p in self.rows[case] if p['mode']=='asymmetric')
        i = r['owner'],r['index']
        _,left,_,right = endpoints(self.poses[case],52)
        def margin(**fields):
            return envelope(dict(r,**fields),left[i],right[i])[1]
        for change in ({'jump':'0.1'},{'projected':'true'},{'mass_after':'0'},
                       {'burn':'1'},{'to':'99'},{'band':'nan'},{'hx':'0'}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                margin(**change)
        self.assertGreater(margin(ck='500'),margin()+.1)
        self.assertGreater(margin(dx='500'),margin()+.1)
        self.assertGreater(margin(vibrating='true',drift='500'),margin()+.1)

    def test_dry_tank_assumptions(self):
        start,left,end,right = endpoints(self.poses['tank-glance'],2)
        self.assertGreater(tank_floor(left,right,end-start)[0][0],70.)
        one = next(iter(left.values()))
        old = one.row
        one.row = dict(old,fuel='1')
        with self.assertRaises(ValueError):
            tank_floor(left,right,end-start)

    def test_stock_diagonal_separation(self):
        result = {r['case']:r for r in calculate(ROOT/'baseline',ROOT/'deadline/stock')}
        self.assertEqual(len(result),12)
        self.assertTrue(all(r['min_gap_m']>0 for r in result.values()))
        for case in ('pair-head','pair-bulk','pair-warp'):
            self.assertEqual(result[case]['radial_tests'],4)
            self.assertLess(result[case]['min_x_gap_m'],0)

    def test_publication_change(self):
        from deadline.evidence import same_geometry
        row = self.poses['pair-preset'][0]
        self.assertFalse(same_geometry([row],[dict(row,owner='42')]))
        self.assertFalse(same_geometry([row],[dict(row,x=str(float(row['x'])+.0001))]))
        self.assertTrue(same_geometry([row],[dict(row,fuel='0')]))

    def test_guard_link_requires_identical_motion(self):
        from deadline.match import correspond
        steps = {'steps.csv':'base'}
        trial = {**steps,'motion.csv':'recorded'}
        correspond('pair-head',steps,trial,'recorded')
        for edited in ({'steps.csv':'changed'},{'motion.csv':'changed'}):
            with self.assertRaises(ValueError):
                correspond('pair-head',steps,{**trial,**edited},'recorded')
        with self.assertRaises(ValueError):
            correspond('pair-head',steps,steps,None)
        with self.assertRaises(ValueError):
            correspond('tank-glance',steps,trial,None)
        with self.assertRaises(ValueError):
            correspond('pair-head',steps,steps,'recorded')
