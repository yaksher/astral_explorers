import unittest
from study import *
from reduce import stats, compare
from collections import Counter


class TestStudy(unittest.TestCase):
    def test_order(self):
        sequence = rows(here/'order.csv')
        assert list(order())==(here/'order.csv').read_text().splitlines()
        assert len(sequence)==108
        for case in cases:
            assert Counter(r['order'] for r in sequence if r['case']==case and r['position']=='1')==Counter(
                {''.join(p):2 for p in permutations('468')})
        assert Counter(''.join(r['case'] for r in sequence[i:i+9:3]) for i in range(0,108,9))==Counter(
            {''.join(p):2 for p in permutations(cases)})

    def test_ranges(self):
        a = [1000]+list(range(1,181))
        r = stats(a,'250',0)
        assert (r['at0'],r['p95'],r['p99'],r['peak'])==(1000,172,180,1000)
        warm = stats(a,'250',30)
        assert 'at0' not in warm and warm['peak']==180 and warm['at101']==101
        x = stats([16.67,33.33]+[0]*179,'500',0)
        assert x['over16.67']==1 and x['over33.33']==0

    def test_pairs(self):
        assert compare([10,20],[8,25],'peak',[[0,1]]*10000)['gain']<0
        assert compare([0,1],[1,1],'over16.67',[[0,1]]*10000)['gain']==-.5


if __name__=='__main__':
    unittest.main()
