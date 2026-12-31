"""Exercise the checks with corrupt copies of the pinned observations."""
from pathlib import Path
import sys
import unittest
import check


class Audit(unittest.TestCase):
    def setUp(self):
        log = (SOURCE / '30720/events.log').read_text()
        self.raw = check.records(log.splitlines(), 30720)

    def alter(self, suffix, field, change, verify=check.validate):
        verify(self.raw, 30720)
        self.raw[1., .0201, *suffix][field] += change
        with self.assertRaises(AssertionError):
            verify(self.raw, 30720)

    def test_shifted_witness(self):
        self.alter(('true', 'rim', '2'), 'az', 1e-7)

    def test_unaccounted_pulse(self):
        self.alter(('false', 'body', 'tail', '1'), 'remaining', 1e-3)

    def test_handoff(self):
        self.alter(('true', 'state', 'tail'), 'handoffs', 1)

    def test_late_jam(self):
        self.alter(('false', 'body', 'tail', '0'), 'jam', 1)

    def test_unequal_moment(self):
        self.alter(('true', 'match', '1', 'shape'), 'delta_m', 1e-4, check.matches)

    def test_unequal_budget(self):
        self.alter(('true', 'match', '0', 'exp'), 'allowance', 1., check.matches)

    def test_changed_centroid(self):
        self.alter(('true', 'match', '0', 'centroid'), 'centroid', 1e-5, check.matches)


if __name__ == '__main__':
    SOURCE = Path(sys.argv.pop(1))
    unittest.main()
