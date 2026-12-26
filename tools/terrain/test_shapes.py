"""Mesh projection and independent checks on the six shipped terrain grids."""

from itertools import product
import unittest

import numpy as np

from atlas import HEADER
from shapes import MESHES, ROOT, WIDTH, globe_rays, rasterize


def read_atlas(world):
    with (ROOT / "content/terrain" / f"{world}.dem").open("rb") as data:
        magic, width, mask, step = HEADER.unpack(data.read(HEADER.size))
        if magic != b"DEM\x01" or width != WIDTH:
            raise ValueError(f"Unexpected header for {world}")
        n = width**2 // 2
        heights = np.fromfile(data, "<i2", count=n).reshape(-1, width) * step
        if not mask:
            return heights, None
        data.seek(HEADER.size + 4 * (width**2 - 16) // 3)
        coverage = np.fromfile(data, "u1", count=n).reshape(-1, width) / 255
        return heights, coverage


def sphere_mean(values):
    area = -np.diff(np.cos(np.linspace(0, np.pi, values.shape[0] + 1)))
    return np.average(values, weights=area, axis=0).mean()


class ShapeTests(unittest.TestCase):
    def test_outermost_hit_of_two_closed_octahedra(self):
        triangles = []
        for signs in product([-1, 1], repeat=3):
            face = np.diag(signs) * [2, 3, 4]
            if np.prod(signs) < 0:
                face = face[::-1]
            triangles.extend([face, face / 2])
        rays = globe_rays(64)
        radii = np.zeros(rays.shape[:2])
        rasterize(np.asarray(triangles), rays, radii)
        expected = 1 / np.sum(np.abs(rays) / [2, 3, 4], axis=-1)
        np.testing.assert_allclose(radii, expected, atol=1e-12, rtol=0)

    def test_volume_matches_the_original_polyhedra(self):
        for world, mesh in MESHES.items():
            with self.subTest(world=world):
                heights, coverage = read_atlas(world)
                self.assertIsNone(coverage)
                radius_km = (heights + mesh.radius_m) / 1000
                volume = sphere_mean(radius_km**3) * 4 * np.pi / 3
                self.assertAlmostEqual(volume / mesh.volume_km3, 1, delta=1e-5)

    def test_landmarks_in_east_longitude(self):
        # Atlas elevation relative to the body's in-game reference sphere, in metres.
        sites = [
            ("vesta", 8.98, -20.45, 4500, 6500),     # Marcia
            ("ceres", -10.48, -43.8, 13500, 15000),  # Ahuna Mons
            # Both Dawn HAMO and the separate SPC radius grid resolve these scarps.
            ("ceres", -35.5, -113, -1200, -600),   # Urvara's northern rim
            ("ceres", -36.5, -113, -5100, -3800),
            ("ceres", 4, -16, 10200, 11300),       # west of Rongo
            ("ceres", 4, -14, 5800, 6900),
            ("phobos", 1, -49, -500, 500),           # Stickney
            ("deimos", -18.45, 171, 2300, 2500),     # long end
            ("pluto", 19.51, 178.69, -1300, -900),   # Sputnik Planitia
            ("charon", 72.5, -118.2, -10500, -8000), # Caleuche Chasma
        ]
        for world, lat, lon, low, high in sites:
            with self.subTest(world=world):
                heights, coverage = read_atlas(world)
                cell = int((90 - lat) * WIDTH / 360), int((180 + lon) * WIDTH / 360)
                self.assertTrue(low < heights[cell] < high)
                if coverage is not None:
                    self.assertEqual(coverage[cell], 1)

    def test_new_horizons_coverage_leaves_dark_regions_open(self):
        for world, area in [("pluto", 0.7733), ("charon", 0.7338)]:
            with self.subTest(world=world):
                heights, coverage = read_atlas(world)
                self.assertAlmostEqual(sphere_mean(coverage), area, delta=0.001)
                np.testing.assert_array_equal(heights[-10:], 0)
                np.testing.assert_array_equal(coverage[-10:], 0)


if __name__ == "__main__":
    unittest.main()
