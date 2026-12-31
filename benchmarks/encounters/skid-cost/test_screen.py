"""Offline cross-check of the scalar screen against ordered 64-bit masks."""
import math
import unittest


def bins(lo, hi, key):
    def ix(x):
        return min(15, max(0, math.floor(x / 4) - key * 16))
    return ix(math.nextafter(lo, -math.inf)), ix(math.nextafter(hi, math.inf))


def interval(key, stroke):
    a, b, radius = stroke
    pad = radius + 0.101
    return [bins(min(x, y) - pad, max(x, y) + pad, k) for x, y, k in zip(a, b, key)]


def masks(key, records):
    assert len(records) == 64
    axes = [([0] * 16, [0] * 16) for _ in key]
    for i, cut in enumerate(records):
        ranges = interval(key, cut) if cut else [(0, 15)] * 3
        for (lower, upper), (lo, hi) in zip(axes, ranges):
            lower[lo] |= 1 << i
            upper[hi] |= 1 << i
    for lower, upper in axes:
        for i in range(1, 16):
            lower[i] |= lower[i - 1]
            upper[-1-i] |= upper[-i]
    return axes


def lookup(table, q):
    bits = (1 << 64) - 1
    for (lower, upper), (lo, hi) in zip(table, q):
        bits &= lower[hi] & upper[lo]
    while bits:
        yield (bits & -bits).bit_length() - 1
        bits &= bits - 1


def may_reach(cut, p, travel):
    if not cut:
        return True
    a, b, radius = cut
    return all(abs(2 * x - (y + z)) <= abs(y - z) + 2 * (radius + travel + 0.1)
               for x, y, z in zip(p, a, b))


class Masks(unittest.TestCase):
    def test_signed_grid_rim_and_endpoint(self):
        for base in (-6371008, -128, -64, 0, 64, 6371008):
            key = (base // 64, 0, -1)
            records = [((base + i, 0., -i), (base - i / 2, 3., -i), 0.25 + i % 4)
                       for i in range(64)]
            records[0] = records[17] = None  # non-skids always survive
            records[-1] = ((base - 64., 0., -52.), (base, 0., -52.), 0.25)
            table = masks(key, records)
            for x in [base - 4., base, base + 4., base + 32., base + 64., base + 0.35]:
                for direction in [-math.inf, x, math.inf]:
                    for travel in (0., 2.001, 32., 64.):
                        p = (math.nextafter(x, direction), 0., -52.)
                        q = [bins(c - travel, c + travel, k) for c, k in zip(p, key)]
                        proposed = list(lookup(table, q))
                        scalar = [i for i, cut in enumerate(records)
                                  if not cut or all(b >= c and d >= a for (a, b), (c, d)
                                                    in zip(interval(key, cut), q))]
                        self.assertEqual(scalar, proposed)
                        required = [i for i, cut in enumerate(records) if may_reach(cut, p, travel)]
                        self.assertEqual(required, [i for i in proposed if may_reach(records[i], p, travel)])

    def test_seal_only_after_sixteen_more_bucket_entries(self):
        for count in range(200):
            grouped = 64 * (max(0, count - 16) // 64)
            ids = [3 * i for i in range(count)]
            tail = set(ids[grouped:])
            self.assertTrue(set(ids[-16:]) <= tail)
            self.assertEqual(grouped, 64 * ((max(0, count - 16) // 8) // 8))


if __name__ == "__main__":
    unittest.main()
