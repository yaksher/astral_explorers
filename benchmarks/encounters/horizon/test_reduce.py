"""Small replay tests. No Cargo build or game required."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from reduce import CASES, parse, reach


def interval(start, length, limit, kind='floor', speed=50):
    until = start + length
    return f"""A {start} {start + 4*length} {4*length} 20 0 3 5 0 0
W 2 {speed}
B {start + 4*length} 0 0
R {kind} {length}
A {start} {until} {length} 20 0 3 5 0 0
B {until} 0 0
F
N {until} {limit} false false false 3 20 0 5 0 0
"""


# Binary fractions give exactly representable simulated epochs.
D = 1 / 4096
START = 'T 0 0 0 0\nP 0 0.01 false false 1\n'
END = 'H 0.001 1 2 Tank Tank 30\nU 0.001 abcd false 0 0\n'
STOCK = START + ''.join(interval(i * D, D, 4 * D) for i in range(3)) + END


def read(trace, arm="stock"):
    with TemporaryDirectory() as d, patch.dict(CASES, {'s': ('parked', '1', '1')}):
        root = Path(d) / arm / '1'
        root.mkdir(parents=True)
        (root / 's.log').write_text(trace)
        (root / 's-work.csv').write_text('trials,hits\n6,1\n')
        return parse(root, 's')


class TestHorizon(unittest.TestCase):
    def test_repeat_and_actual_reach(self):
        r = reach(read(STOCK))
        self.assertEqual((r['floor_spans'], r['consecutive'], r['next_trial']), (3, 2, 1))
        self.assertEqual((r['eligible_over_cap'], r['eligible_within_cap']), (1, 1))
        short = STOCK.replace(f'B {6*D}', f'B {4*D}')
        r = reach(read(short))
        self.assertEqual((r['proposal_over_2x'], r['actual_over_2x']), (1, 0))

    def test_resets(self):
        for mark in ('S', 'C', 'P 0 0.01 false false 1'):
            trace = STOCK.replace(f'A {D} ', f'{mark}\nA {D} ', 1)
            self.assertEqual(reach(read(trace))['eligible_over_cap'], 0)
        self.assertEqual(reach(read(STOCK.replace('W 2 50', 'W 2 9', 1)))['eligible_over_cap'], 0)
        self.assertEqual(reach(read(STOCK.replace('R floor', 'R sweep', 1)))['eligible_over_cap'], 0)

    def test_earlier_absolute_restart_is_not_a_rejected_chord(self):
        trace = STOCK.replace('B ', 'E 0.0001\nB ', 1)
        t = read(trace)
        self.assertEqual(reach(t)['eligible_over_cap'], 0)
        self.assertEqual(sum(a.early for a in t[0].trials), 1)
        self.assertEqual(sum(a.kind == 'floor' for a in t[0].trials), 3)

    def test_only_next_actual_attempt_is_capped(self):
        trace = STOCK.replace(f'N {2*D} ', f'K {2*D} {4*D} {2*D}\nN {2*D} ')
        trace = trace.replace(f'A {2*D} {6*D}', f'L {2*D} {6*D} {4*D}\nA {2*D} {4*D}')
        trace = trace.replace(f'B {6*D}', f'B {4*D}')
        t = read(trace, 'chord')[0]
        self.assertEqual(t.spans[1].limit, 4*D)
        self.assertEqual(t.spans[1].next.proposal, 4*D)
        self.assertEqual(len(t.caps_applied), 1)
        with self.assertRaises(AssertionError):
            read(trace.replace('W 2 50', 'W 2 1', 1), 'chord')

    def test_bad_cap_and_clock_fail(self):
        bad = STOCK.replace('N ', 'K 0.001 0.002 0.0001\nN ', 1)
        for trace in [bad, STOCK.replace('H 0.001', 'H 0.002'), STOCK.replace('false 0 0\n', 'true 0 0\n')]:
            with self.assertRaises(AssertionError):
                read(trace)


if __name__ == '__main__':
    unittest.main()
