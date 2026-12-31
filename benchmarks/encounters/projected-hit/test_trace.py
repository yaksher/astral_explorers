"""Reject plausible but incorrect attributions, using the exported observations."""
import gzip
import json
import unittest

import verify as v


class Trace(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with gzip.open(v.HERE/'results/records.json.gz') as f:
            cls.packet=json.load(f)

    def setUp(self):
        v.DATA=v.unpack(self.packet)

    def test_common_start(self):
        v.compare_sources()
        v.one(20,'pose','accepted',id='27')['center']=v.one(20,'pose','start',id='27')['center']
        with self.assertRaises(AssertionError):
            v.compare_sources()

    def test_disappearing_contact(self):
        v.one(19,'reached')['kept']='true'
        with self.assertRaises(AssertionError):
            list(v.rows())

    def test_stale_depth_does_not_get_replaced_in_prepare(self):
        v.one(20,'row','solved')['depth']='1.0924473728857604'
        with self.assertRaises(AssertionError):
            list(v.rows())

    def test_floor_gate(self):
        v.one(20,'point','p11',id='27')['vn']='0'
        with self.assertRaises(AssertionError):
            v.ground(20,'p11')

    def test_filtered_journal_cannot_replace_full(self):
        r=v.one(20,'step','p2',id='27',phase='free')
        r['full']=r['selected']
        with self.assertRaises(AssertionError):
            list(v.terrain(self.packet))

    def test_hit_replay_matches_real_swap(self):
        v.one(20,'state','p2')['digest']=v.one(20,'state','proposal')['digest']
        with self.assertRaises(AssertionError):
            list(v.probes())


if __name__=='__main__':
    unittest.main()
