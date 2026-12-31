"""Regression checks on the recorded failure, not acceptance thresholds for a repair."""
from collections import Counter
import csv
import gzip
import json
import unittest

from report import HERE, check_markers, report


class Replay(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data = report(HERE/'results')
        cls.by_seq = {name: {int(r['seq']):r for r in cls.data[name]}
                      for name in ['advances','contacts','loading']}

    def test_control_marker_cannot_change(self):
        data = json.load(gzip.open(HERE/'results/poses.json.gz'))['500']
        data['markers'][56]['state'] = 'changed'
        with self.assertRaises(AssertionError):
            check_markers(data)

    def test_previous_observer(self):
        old = HERE.parent/'impact-depth/results'
        data = json.load(gzip.open(HERE/'results/poses.json.gz'))
        with (old/'controls.csv').open() as f:
            for r in csv.DictReader(f):
                if r['arm']=='after':
                    self.assertEqual(data['source'],r['source'])
                    for key in ['starts','markers']:
                        self.assertEqual(data[r['speed']]['digests'][key],r[key])
        saved = {'prior-56':'4282','accepted-56':'4287','peak-56':'4293',
                 'end-56':'4352','end-57':'4382','end-58':'4419',
                 'elapsed-56-1':'4366','elapsed-56-2':'4403'}
        near = {r['seq']:r for r in data['500']['near']}
        with (old/'geometry.csv').open() as f:
            for row in csv.DictReader(f):
                if row['arm']=='after' and row['speed']=='500' and row['label'] in saved:
                    q = saved.pop(row['label'])
                    self.assertEqual(data['500']['clock'][q]['time'],row['s'])
                    self.assertEqual(-float(near[q]['gap']),float(row['support_m']))
        self.assertFalse(saved)

    def test_inherited_control(self):
        table = {r['label']:r for r in self.data['controls']}
        self.assertLess(table['seated-1']['upper_m'], .000005)
        for label in ['before-cut','new-pair']:
            self.assertGreater(table[label]['lower_m'], .5685)
        self.assertLess(table['new-pair']['cap_jump_m'], 2e-9)
        for name in ['before-27','after-27','before-29','after-29']:
            self.assertLess(table[name]['upper_m'], -39)

    def test_first_hit_and_shortcuts(self):
        moves = self.by_seq['advances']
        self.assertLess(moves[4075]['upper_m'], -.181)
        first = moves[4078]
        self.assertLess(first['last_free_upper_m'], -.021)
        self.assertGreater(first['lower_m'], .0013)
        self.assertEqual(first['route'], 'ordinary')
        self.assertEqual(first['cast_m'], '0')
        self.assertEqual(first['lower_m'], first['post_lower_m'])
        counts = Counter(r['route'] for r in moves.values())
        self.assertEqual(counts, {'ordinary':1,'loaded':11,'uniform-slide':9,
                                  'curved-slide':28,'none':22})
        for key, route in [(4133,'curved-slide'),(4287,'loaded'),(4404,'curved-slide')]:
            self.assertEqual(moves[key]['route'], route)
            self.assertEqual(moves[key]['limit'], 'inf')
            self.assertGreater(float(moves[key]['align']), .995)
            self.assertEqual(moves[key]['supported'], 'true' if key==4287 else 'false')
        self.assertGreater(moves[4133]['minus_shifts_lower_m'], .31)
        self.assertGreater(self.by_seq['loading'][4133]['bed_delta_m_s'], 73)
        self.assertGreater(moves[4287]['minus_shifts_lower_m'], 1.46)
        self.assertGreater(moves[4287]['post_lower_m'], 1.464)
        self.assertEqual([k for k,r in moves.items() if r['route']=='none' and r['lower_m']], [4308])

    def test_position_and_energy(self):
        rows = self.by_seq['contacts']
        self.assertEqual(sum(float(r['elapsed'])==0 for r in rows.values()),8)
        peak = rows[4288]
        self.assertAlmostEqual(float(peak['normal_Ns']),235234.791254,places=4)
        self.assertAlmostEqual(peak['work_J'], -4042191.966,places=2)
        self.assertGreater(peak['want27_m'], .112)
        self.assertAlmostEqual(peak['shift27_m'], .100,places=8)
        self.assertEqual(peak['floor_rows'], 0)
        self.assertEqual(peak['limits'], 1)
        self.assertGreater(rows[4302]['floor_Ns'], 6682000)
        self.assertGreater(sum(r['split_J'] for r in rows.values()), 8.8e6)
        self.assertLess(sum(r['work_J'] for r in rows.values()), -448.7e6)

    def test_return_and_recovery(self):
        moves = self.by_seq['advances']
        ground = [r for r in self.data['ground'] if r['seq']=='4404']
        self.assertEqual([r['separating'] for r in ground], ['1','1','1','0'])
        self.assertLess(ground[-1]['wall_bowls_m'], -3.47)
        self.assertGreater(ground[-1]['shift_m'], 1.154)
        self.assertGreater(ground[-1]['work_J'], 241000)
        self.assertLess(moves[4404]['last_free_upper_m'], -.059)
        self.assertGreater(moves[4404]['post_lower_m'], .978)
        self.assertEqual(float(moves[4404]['pair_Ns']),0)
        follow = {r['tick']:r for r in self.data['recovery']}
        self.assertAlmostEqual(follow[56]['depth2_m'], .00202179,places=7)
        self.assertLess(follow[58]['depth2_m'], -.61)
        self.assertTrue(all(r['upper_m']<0 for k,r in moves.items() if k>=4485))


if __name__ == '__main__':
    unittest.main()
