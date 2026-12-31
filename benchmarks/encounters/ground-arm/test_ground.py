"""Small portable checks plus an optional comparison with the original worker rows."""
from itertools import takewhile
from pathlib import Path
import sys
import unittest

from field import J, M, add, anchor, data, gap, magnitude, o, rec, sub, unit, w, w2
from bound import certificates, clearance, tube
from check import account, closing, edits, profile
from export import read_audit, records
from support import intersect, patch, solve, tensor


class TestArm(unittest.TestCase):
    def test_tangent_and_journal(self):
        e = edits()
        self.assertLess(e['distance_to_pole_m'], .074)
        self.assertGreater(e['distance_to_center_m'], 9.66)
        self.assertLess(float(rec['gap']), -.072)
        self.assertGreater(gap(anchor), .547)
        self.assertGreater(gap(anchor, True), .86)

    def test_material_witness(self):
        p = profile()
        for name in ['end', 'selected']:
            self.assertGreater(p[name]['free']['bowls_m']-p[name]['prior_bowls_m'], .526)
            self.assertGreater(p[name]['projected']['full_m'], .934)
        self.assertLess(p['buried']['projected']['bowls_m'], -2.78)
        self.assertLess(p['buried']['vn_out'], -8.89)

    def test_separate_torque_and_damping(self):
        x = account()
        self.assertGreater(magnitude(sub(tensor(sub(w2,w)), M)), 3213)
        self.assertAlmostEqual(x['contact_J'], -20555100.64438, places=4)
        self.assertAlmostEqual(x['damping_J'], -14591.45746, places=4)
        self.assertLess(magnitude(x['proxy']['outgoing_m_s']), .005)

    def test_closing_at_the_eventual_pair_arms(self):
        x = closing()
        self.assertAlmostEqual(x['arrival_m_s'], 67.86101973, places=6)
        self.assertGreater(x['torque_m_s'], 52.58)
        self.assertLess(x['rolling_m_s'], -.0225)
        self.assertAlmostEqual(x['ground_m_s'], 73.8472382, places=6)

    def test_positive_patch_and_residuals(self):
        for projected in (False,True):
            for full in (False,True):
                rows = patch(projected,full)
                self.assertTrue(all(r['vn_in'] < -40 and r['work_J'] < 0 for r in rows))
                self.assertLess(min(r['vn_out'] for r in rows), -17.)
                self.assertGreater(max(r['vn_out'] for r in rows), 15.)
        with self.assertRaises(AssertionError):
            intersect(.2,.2,.201,False,o)
        with self.assertRaises(AssertionError):
            solve([(1.,1.), (1.,1.)], (0.,1.))

    def test_solid_cover_and_guard(self):
        x = certificates()
        self.assertGreater(x['force_line']['gap_lower_m'], .033)
        self.assertGreater(x['slow_surface']['gap_lower_m'], .009)
        self.assertLess(clearance(add(o, anchor), .001), gap(anchor))
        # A wider tube reaches unresolved sites. A finite search is required
        # to fail closed rather than silently count such cells as clear.
        with self.assertRaises(AssertionError):
            tube(unit(J), .5, filled=True)


def history(root):
    """Read the two small windows directly, stopping well before later events."""
    checks = []
    for workers in (1,4):
        path = root / f'500-{workers}'
        assert list(records(path,'markers')) == data['markers']
        def selected(rows, seqs):
            return [r for r in takewhile(lambda r: int(r['seq']) <= max(seqs), rows)
                    if int(r['seq']) in seqs]
        events = {4132,4133,4134}
        trace = selected(read_audit(path/'audit.csv'),events)
        assert trace == selected(data['audit'],events)
        around = {4125,4133,4142}
        observed = selected(records(path,'floor'),around)
        expected = selected(data['floor'],around)
        for x,y in zip(observed,expected):
            body = data['journals'].get(y['journal'],'')
            assert x == dict(y,journal=body)
        assert len(observed) == len(expected) > 0
        checks.append((len(trace),len(observed)))
    assert checks[0] == checks[1]
    print('One and four workers match the 181 markers and audit/floor rows', checks[0])


if __name__ == '__main__':
    if len(sys.argv) == 3 and sys.argv[1] == '--history':
        history(Path(sys.argv[2]))
    else:
        unittest.main()
