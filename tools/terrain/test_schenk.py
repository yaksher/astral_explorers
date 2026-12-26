"""Offline checks of digitized Voyager 2 elevation plates."""

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import numpy as np
from PIL import Image

from schenk import DEFAULT_CACHE, _digitize, _interior, _sinusoidal, survey


class PlateTests(unittest.TestCase):
    def test_elevation_legend_and_partial_coverage(self):
        # A partially valid bin uses the heights of the valid posts only.
        plate = np.tile(np.array([255, 0, 51, 51, 102, 153, 0, 0], dtype=np.uint8), (4, 1))
        heights, area = _digitize(plate, 4000, 4)
        np.testing.assert_allclose(heights, [[4000, -2400, 0, 0]] * 2, atol=1e-9)
        np.testing.assert_allclose(area, [[0.5, 1, 1, 0]] * 2)

    def test_hole_erosion_and_wrap(self):
        plate = np.full((4, 8), 150, dtype=np.uint8)
        plate[1, 0] = 17  # compression ringing inside a gap
        expected = np.full_like(plate, 150)
        expected[1, [-1, 0, 1]] = 0
        expected[[0, 2], 0] = 0
        np.testing.assert_array_equal(_interior(plate), expected)

    def test_sinusoidal_projection_and_crop(self):
        # At +60 latitude, +90 longitude is 1/8 of the globe width
        # east of center. A white margin stands in for the scale bar.
        with TemporaryDirectory() as folder:
            path = Path(folder) / "panel.png"
            plate = np.zeros((180, 360), dtype=np.uint8)
            plate[25:36, 216:235] = 204
            plate[120:] = 255
            Image.fromarray(plate).save(path)
            h, a = _sinusoidal(path, 360, (180, 90), (360, 180), (0, 0, 360, 100))
            self.assertEqual(a[30, 270], 1)
            self.assertAlmostEqual(h[30, 270], 300)
            self.assertEqual(a[30, 225], 0)
            self.assertTrue((a[90:] == 0).all())

    def test_published_plates_when_cached(self):
        # Sample registration and legend conversion before outer.py blends
        # with the independently derived photo relief at incomplete margins.
        checks = {
            "miranda": (512, 0.3746, [(-45, -80, 2611), (-45, -60, -1947)]),
            "titania": (512, 0.2687, [(-30, -40, 6435), (-45, -80, -4809)]),
            "triton": (1024, 0.1261, [(30, -20, 164), (15, 20, -89), (0, 20, 117)]),
        }
        for world, (n, fraction, sites) in checks.items():
            with self.subTest(world=world):
                try:
                    h, a = survey(world, DEFAULT_CACHE, False, n)
                except FileNotFoundError:
                    self.skipTest("Populate the cache with schenk.py --fetch to check the real plates.")
                self.assertEqual(h.shape, (n // 2, n))
                self.assertTrue((a[:n // 12] == 0).all())
                self.assertTrue((h[a == 0] == 0).all())
                weights = np.sin(np.pi * (np.arange(len(a)) + 0.5) / len(a))
                self.assertAlmostEqual(np.average(a.mean(axis=1), weights=weights),
                                       fraction, delta=0.001)
                for lat, lon, metres in sites:
                    index = int((90 - lat) * n / 360), int((180 + lon) * n / 360)
                    self.assertEqual(a[index], 1)
                    self.assertAlmostEqual(h[index], metres, delta=20)


if __name__ == "__main__":
    unittest.main()
