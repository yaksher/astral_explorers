"""Offline checks for Ganymede band agreement and footprint reduction."""

import unittest

import numpy as np

from ganymede import band_consensus, combine_pairs, jc, rasterize


class GanymedeTests(unittest.TestCase):
    def test_pair_agreement_and_sensitivity(self):
        def samples(indices, z, sensitivity):
            sites = np.asarray(indices)
            axis = jc.radial(sites * 10., sites * -5.)
            return sites, np.array(z), np.full(len(z), sensitivity), axis

        pairs = {(0, 1): samples([0, 1, 2, 3], [1, 2, 2, 1], 2.),
                 (0, 2): samples([0, 1, 2], [1.5, 1, 2], 4.),
                 (1, 2): samples([2], [0], 1.),
                 (2, 3): samples([0, 3, 4], [1, 1.2, 3], 1.)}
        # A weak fourth pair cannot create or change any accepted site.
        lat, lon, h = combine_pairs(pairs, 5)
        np.testing.assert_allclose(h, [1.1, 2., 1.])
        np.testing.assert_allclose(lat, [0., 20., 30.])
        np.testing.assert_allclose(lon, [0., -10., -15.])

    def test_published_relief_checks(self):
        with np.load(jc.ROOT / "content/terrain/ganymede-stereo.npz") as data:
            h, count = data["heights_m"], data["support"]
        self.assertEqual(h.shape, (512, 1024))
        self.assertEqual(count.shape, h.shape)
        self.assertTrue(np.all(h[count == 0] == 0))
        row, col = np.nonzero(count)
        self.assertTrue(17000 < len(row) < 21000)
        self.assertTrue(np.all(count[row, col] >= 4))
        lat, lon = 90 - (row+.5)*360/1024, (col+.5)*360/1024 - 180
        z = h[row, col]
        tros = np.hypot(lat-11.14, .981*(lon+27.26))*45.92
        pit = np.median(z[tros < 12])
        floor = np.median(z[(tros >= 18) & (tros < 30)])
        rim = np.median(z[(tros >= 40) & (tros < 55)])
        self.assertTrue(650 < rim - floor < 1350)
        self.assertTrue(450 < floor - pit < 1100)
        dome = np.hypot(lat-.5, lon-1.5)*45.92
        regional = np.median(z[(dome >= 350) & (dome < 500)])
        self.assertTrue(2000 < np.median(z[dome < 150]) - regional < 3300)

    def test_band_consensus(self):
        h = np.array([[1, 1.5, np.nan], [2, 2.2, 2.4],
                      [1, 1.51, 1.2], [np.nan, 3, np.nan],
                      [np.nan, np.nan, np.nan]])
        np.testing.assert_allclose(band_consensus(h),
                                   [1.25, 2.2, np.nan, np.nan, np.nan],
                                   equal_nan=True)

    def test_raster_footprint(self):
        lat, lon, z = [], [], []

        def cell(y, x, values):
            for i, value in enumerate(values):
                lat.append(y + 0.2 + i * 0.1)
                lon.append(x + 0.3)
                z.append(value)

        # A coherent northern patch and a southern patch at different heights.
        for y in (10, 11, 12):
            for x in (20, 21, 22):
                cell(y, x, [1.2346] * 4)
        for y in (-12, -11, -10):
            for x in (20, 21, 22):
                cell(y, x, [-2.3456] * 4)
        cell(30, 30, [1] * 4)  # isolated
        cell(11, 23, [-5, -5, 5, 5])  # excessive MAD
        cell(11, 24, [1] * 3)  # insufficient sites
        heights, support = rasterize(np.array(lat), np.array(lon), np.array(z), width=360)
        self.assertEqual(heights.shape, (180, 360))
        self.assertEqual(heights.dtype, np.int16)
        self.assertEqual(support.dtype, np.uint8)
        # Cell centers at latitude 11.5 and -10.5, longitude 21.5.
        self.assertEqual(heights[78, 201], 1235)
        self.assertEqual(heights[100, 201], -2346)
        self.assertEqual(support[78, 201], 4)
        self.assertEqual(support[59, 210], 0)
        self.assertEqual(support[78, 203], 0)
        self.assertEqual(support[78, 204], 0)


if __name__ == "__main__":
    unittest.main()
