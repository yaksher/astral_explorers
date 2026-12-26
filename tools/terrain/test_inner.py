"""Offline checks on the resampler and the actual inner-world atlases."""

import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

import numpy as np

from atlas import HEADER
from inner import GRIDS, ROOT, registered_grid, resample, source_path


class InnerTerrain(unittest.TestCase):
    def test_area_weighted_partial_cells(self):
        # A 60-degree polar band covers half of one hemisphere. The
        # westernmost 60 degrees cover two thirds of a target column.
        grid = np.zeros((3, 6))
        grid[0, 0] = 30
        grid[2, 5] = -60
        np.testing.assert_allclose(resample(grid, 4), [[10, 0, 0, 0], [0, 0, 0, -20]])

    def test_reject_changed_source(self):
        with tempfile.TemporaryDirectory() as root:
            (Path(root) / "mars_relief_06m_p.grd").write_bytes(b"error page")
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                source_path("mars", Path(root), False)

    def test_half_turn_applies_only_to_mercury_relief(self):
        grid = np.arange(32).reshape(4, 8)
        with patch("inner.load_grid", return_value=grid):
            for world in GRIDS:
                result = registered_grid(world, Path("fixture"))
                expected = np.hstack((grid[:, 4:], grid[:, :4])) if world == "mercury" else grid
                np.testing.assert_array_equal(result, expected)

    def test_landmarks(self):
        # Latitude, east longitude, lower and upper expected metres.
        sites = {
            "mercury": [(27.66, 57.37, -5500, -4600), (-8.96, 61.35, 3600, 4600)],
            "venus": [(64.75, 3.25, 9400, 11000), (46, 69, -3500, -1000)],
            "earth": [(28, 87, 5000, 7000), (11.35, 142.2, -11000, -8700)],
            "moon": [(0.67, 23.47, -2200, -1600), (5.4, -158.65, 9600, 11000)],
            "mars": [(18.65, -133.8, 19000, 22000), (-42, 70, -7500, -5000)],
        }
        self.assertEqual(sites.keys(), GRIDS.keys())
        for world, samples in sites.items():
            path = ROOT / "content/terrain" / f"{world}.dem"
            with path.open("rb") as source:
                magic, n, mask, step = HEADER.unpack(source.read(HEADER.size))
                self.assertEqual((magic, n, mask), (b"DEM\x01", GRIDS[world][0], 0))
                level = np.fromfile(source, dtype="<i2", count=n * n // 2).reshape(-1, n)
            for lat, lon, low, high in samples:
                with self.subTest(world=world, lat=lat, lon=lon):
                    height = step * level[int((90 - lat) * n / 360), int((180 + lon) * n / 360)]
                    self.assertGreater(height, low)
                    self.assertLess(height, high)


if __name__ == "__main__":
    unittest.main()
