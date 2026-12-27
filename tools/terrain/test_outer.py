"""Offline checks on regional DTM registration and the baked outer moons."""

from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import numpy as np
from PIL import Image

from atlas import HEADER
from outer import (ISIS_NULL, PHOTOS, ROOT, TITAN_MISSING, ganymede_dem, insert_local,
                   patch_europa, patch_projected, stereo_fill, titan_nodes)


def read_atlas(world):
    data = (ROOT / "content/terrain" / f"{world}.dem").read_bytes()
    magic, n, mask, step = HEADER.unpack_from(data)
    if magic != b"DEM\x01":
        raise ValueError(f"Not a terrain atlas: {world}")
    count = n * n // 2
    height = np.frombuffer(data, "<i2", count, HEADER.size).reshape(-1, n) * step
    area = np.ones_like(height)
    if mask:
        levels = sum(w * w // 2 for w in (1 << i for i in range(3, n.bit_length())))
        area = np.frombuffer(data, "u1", count, HEADER.size + 2 * levels).reshape(-1, n) / 255
    return height, area


class OuterTerrain(unittest.TestCase):
    def test_titan_sparse_grid_registration_and_missing_pole(self):
        # The upper left tile starts one post east and south of the corner.
        # The final column holds the seam. Both grids use that convention.
        tiles = np.full((2, 3, 360, 480), 17, dtype="<f4")
        tiles[0, -1, 0, -1] = -501
        tiles[1, 1, 0, 0] = -307
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "radar.zip"
            with ZipFile(path, "w") as src:
                src.writestr("topo_4PPD_interp.cub", bytes(65536) + tiles.tobytes())
                tiles[0, 0, 0, 0] = TITAN_MISSING
                src.writestr("topo_4PPD.cub", bytes(65536) + tiles.tobytes())
            raw = titan_nodes(path, interpolated=False)
            full = titan_nodes(path, interpolated=True)
        for grid in [raw, full]:
            self.assertEqual(grid.shape, (721, 1440))
            self.assertEqual(grid[1, 0], -501)
            self.assertEqual(grid[361, 481], -307)
        self.assertTrue(np.all(raw[0] == TITAN_MISSING))
        self.assertTrue(np.all(full[0] == full[1].mean()))
        self.assertEqual(raw[1, 1], TITAN_MISSING)
        self.assertEqual(full[1, 1], 17)

    def test_iapetus_fill_respects_observations_and_distant_terrain(self):
        rows, cols = np.indices((64, 128))
        mask = (abs(rows - 32) < 10) & (abs(cols - 64) < 10)
        hole = (abs(rows - 32) <= 1) & (abs(cols - 64) <= 1)
        known = mask & ~hole
        stereo = np.where(known, (cols - 64) * 50. - 3000, 0.)
        background = np.full_like(stereo, 1200)
        z, patch = stereo_fill(stereo, known, background, 10)
        np.testing.assert_equal(z[known], stereo[known])
        np.testing.assert_allclose(z[hole], (cols[hole] - 64) * 50. - 3000, atol=.01)
        self.assertFalse(known[hole].any())
        self.assertTrue(patch[hole].all())
        self.assertFalse(patch[32, 84])
        self.assertTrue(patch[32, 83])
        np.testing.assert_equal(z[~patch], background[~patch])
        self.assertTrue(np.all(np.diff(z[32, 73:85]) > 0))

    def test_ganymede_stereo_replaces_only_the_unmapped_share(self):
        with np.load(ROOT / "content/terrain/ganymede-stereo.npz") as data:
            sites = np.flatnonzero(data["support"])[:4]
            stereo = data["heights_m"].astype(float)
        photo = np.full_like(stereo, 300.)
        coverage = np.ones_like(photo)
        coverage.flat[sites] = [1., .25, .25, 0.]

        def patches(world, heights, area, cache, fetch):
            h, a = heights.flat[sites], area.flat[sites]
            insert_local(h, a, np.array([100., -50., -50., 0.]), np.array([1., .5, .5, 0.]))
            insert_local(h, a, np.array([0., 20., -20., 0.]), np.array([0., .5, .5, 0.]))
            heights.flat[sites], area.flat[sites] = h, a
            return heights, area

        # The two half-covered sites retain the original local datums
        # (300 m, then 220 m). JunoCam supplies the remaining quarter.
        with patch("outer.regional_patches", side_effect=patches):
            result, support = ganymede_dem(photo, coverage, None, False)
        expected = [400., 180., 140., 0.] + np.array([0., .25, .25, 1.]) * stereo.flat[sites]
        np.testing.assert_allclose(result.flat[sites], expected)
        np.testing.assert_array_equal(support.flat[sites], 1.)

    def test_relative_stereo_registration(self):
        # A two-cell strip with an arbitrary vertical datum, straddling
        # three atlas cells. The third post is missing. North is up.
        radius = 8 / (2 * np.pi)
        tags = {
            33550: (1.0, 1.0, 0.0),
            33922: (0.0, 0.0, 0.0, -3.5, 1.0, 0.0),
            34736: (0.0, 180.0, 0.0, 0.0, 0.0, radius, radius, 0.0),
        }
        with TemporaryDirectory() as folder:
            path = Path(folder) / "local.tif"
            data = np.array([[990, 1010, ISIS_NULL]], dtype=np.float32)
            Image.fromarray(data).save(path, tiffinfo=tags)
            heights = np.full((4, 8), 100.0)
            area = np.ones_like(heights)
            patch_europa(path, heights, area)
            expected = np.full_like(heights, 100)
            expected[1, 4:7] = [95, 100, 105]
            np.testing.assert_allclose(heights, expected)
            np.testing.assert_allclose(area, 1)

    def test_rotated_orthographic_registration(self):
        # A west-to-east row rotates into a north-to-south strip lying
        # immediately east of the antimeridian, across the equator.
        heights = np.full((16, 32), 100.0)
        area = np.ones_like(heights)
        km = np.array([[0.95, 1.05, ISIS_NULL]])
        patch_projected(km, heights, area, -1, 1, 1, 1, 32 / (2 * np.pi),
                        lat0=0, lon0=180, rotation=-90)
        expected = np.full_like(heights, 100)
        expected[7:9, 0] = [50, 150]
        np.testing.assert_allclose(heights, expected)
        np.testing.assert_allclose(area, 1)

    def test_survey_registration_and_units(self):
        # Latitude, east longitude, lower and upper expected metres.
        sites = {
            "io": [(-10, 88.77, 10000, 17000)],  # Boösaule Montes
            "titan": [(79, 112, -1120, -1040), (10.72, -179.47, 690, 800)],
            "enceladus": [(0, 23.4, 2100, 2240), (-18.1, 75.4, -2500, -2250)],
            "europa": [(2.6, 178.1, 225, 245), (-25.2, 88.9, 110, 125),
                       (8.96, 85.96, -45, -32), (31.11, -143.26, 160, 171)],
            "ganymede": [
                (11.074, -27.246, -1320, -1200), (1.582, -.176, 3680, 3900),
                (-14.59, 40.25, 195, 210), (-15.64, 13.89, 32, 43),
                (-17.5, 167.9, -540, -520), (61.9, -11.8, -250, -230),
                (63.5, -62.7, 550, 575), (13.2, 156.5, 5, 19),
                (-67.3, 158.8, -185, -170), (23.7, 166.1, -530, -510),
                (-9.9, 173.9, 230, 245), (29.5, -7, -395, -375),
                (-38, -166.3, 290, 305), (-12.4, -44.1, 305, 320),
            ],
            "callisto": [(30.6, -141.4, -65, -50), (-3.5, 2, 120, 135)],
            "iapetus": [
                (29, -90, -8400, -8100),    # Falsaron
                (1.2, -95, 7200, 7700),    # stereo ridge
                (0, -130, 12500, 14000),   # modeled western arc
            ],
            "miranda": [(-45, -80, 2540, 2580)],
            "titania": [(-30, -40, 6360, 6400)],
            "triton": [(30, -20, 135, 160)],
        }
        for world, samples in sites.items():
            heights, area = read_atlas(world)
            n = heights.shape[1]
            for lat, lon, low, high in samples:
                with self.subTest(world=world, lat=lat, lon=lon):
                    cell = int((90 - lat) * n / 360), int((180 + lon) * n / 360)
                    self.assertEqual(area[cell], 1)
                    self.assertGreater(heights[cell], low)
                    self.assertLess(heights[cell], high)

    def test_photo_coverage_and_amplitude(self):
        # Area on the sphere after tapering survey boundaries.
        fractions = {"miranda": 0.4052, "titania": 0.3178, "triton": 0.6589}
        limits = {"miranda": 4000, "titania": 7000, "triton": 850, "iapetus": 15400,
                  "ganymede": 4000, "callisto": 2500}
        for world, spec in PHOTOS.items():
            with self.subTest(world=world):
                heights, area = read_atlas(world)
                self.assertEqual(heights.shape, (spec.width // 2, spec.width))
                weights = np.sin(np.pi * (np.arange(len(area)) + 0.5) / len(area))
                self.assertAlmostEqual(np.average(area.mean(axis=1), weights=weights),
                                       fractions.get(world, 1), delta=0.02)
                if world in fractions:
                    self.assertTrue((area[0] == 0).all())
                    self.assertTrue((heights[0] == 0).all())
                    self.assertTrue((area[-1] == 1).all())
                if world not in ("io", "europa"):
                    limit = limits.get(world, spec.amplitude_m)
                    self.assertLessEqual(np.max(np.abs(heights)), limit)
                    self.assertGreater(heights.std(), 10)


if __name__ == "__main__":
    unittest.main()
