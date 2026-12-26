"""Titan polygon parsing, signed shoreline distance and liquid coverage."""

import struct
import unittest

import numpy as np

from titan import CAPS, HEADER, QUANTUM, SIDE, TERRAIN, cap, hits, pyramid, rings


def square(lo, hi):
    return [(lo, lo), (hi, lo), (hi, hi), (lo, hi), (lo, lo)]


def shapefile(parts):
    xy = [point for part in parts for point in part]
    starts = np.cumsum([0] + [len(p) for p in parts[:-1]])
    body = struct.pack("<i4dii", 5, 0, 0, 10, 10, len(parts), len(xy))
    body += struct.pack("<" + "i" * len(starts), *starts)
    body += b"".join(struct.pack("<2d", *p) for p in xy)
    header = bytearray(100)
    struct.pack_into(">i", header, 0, 9994)
    struct.pack_into(">i", header, 24, (108 + len(body)) // 2)
    struct.pack_into("<ii", header, 28, 1000, 5)
    return header + struct.pack(">ii", 1, len(body) // 2) + body


class Titan(unittest.TestCase):
    def test_rings(self):
        parts = [square(0, 10), square(3, 7)[::-1]]
        data = shapefile(parts)
        for actual, expected in zip(rings(data), parts, strict=True):
            np.testing.assert_array_equal(actual, expected)
        for bad in (data[:90], data[:-2], shapefile([parts[0][:-1]])):
            with self.assertRaises(ValueError):
                list(rings(bad))

    def test_shore_and_reduction(self):
        centre = (123000, -456000)
        step = 100

        def projected(part):
            return np.array(centre) + (np.array(part) - 4) * step

        outer = projected(square(1.25, 6.75))
        island = projected(square(3, 5)[::-1])
        distance, area = cap([outer, island], (*centre, step), side=8)
        self.assertGreater(distance[0, 0], 0)
        self.assertLess(distance[2, 2], 0)
        self.assertGreater(distance[3, 3], 0)
        self.assertAlmostEqual(area[1, 1], 0.75 ** 2, delta=0.06)
        self.assertEqual(area[3, 3], 0)
        self.assertEqual(area[2, 2], 1)
        x, y = np.meshgrid(np.arange(8) + 0.5, np.arange(8) + 0.5)
        direct = hits([outer, island], centre[0] + (x.ravel() - 4) * step,
                      centre[1] + (y.ravel() - 4) * step)
        np.testing.assert_array_equal(direct, (distance < 0).ravel())
        levels = list(pyramid(distance, area))
        self.assertEqual([a.shape for a in levels], [(8, 8, 2), (4, 4, 2)])
        self.assertAlmostEqual(levels[1][:, :, 1].mean() / 255,
                               area.mean(), delta=1 / 255)

    def test_packaged_caps_have_dry_margins_and_preserve_area(self):
        data = (TERRAIN / "titan.sea").read_bytes()
        self.assertEqual(HEADER.unpack_from(data), (b"SEA\x01", SIDE, 0, QUANTUM, *CAPS[0], *CAPS[1]))
        base, n = HEADER.size, SIDE
        # Independent projected areas of the original polygons in km²,
        # from summing signed ring areas including all interior islands.
        while n >= 4:
            rows = np.frombuffer(data, "u1", n * n * 4, base).reshape(n, 2 * n, 2)
            for i, reference in enumerate((891170, 21614)):
                tile = rows[:, i * n:(i + 1) * n]
                if n == SIDE:
                    for edge in (tile[:8], tile[-8:], tile[:, :8], tile[:, -8:]):
                        self.assertTrue(np.all(edge == (255, 0)))
                km = CAPS[i][2] * SIDE / n / 1000
                area = tile[:, :, 1].sum() / 255 * km ** 2
                # The smallest levels round tiny fractional areas to bytes.
                self.assertAlmostEqual(area / reference, 1, delta=0.15 / n + 0.001)
            base += rows.nbytes
            n //= 2
        self.assertEqual(base, len(data))


if __name__ == "__main__":
    unittest.main()
