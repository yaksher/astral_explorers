"""Offline checks on the shared spherical resampler, blending and cache."""

import hashlib
from pathlib import Path
import tempfile
import unittest

import numpy as np

from grid import blend, reduce_grid, source_path, taper


class GridTests(unittest.TestCase):
    def test_fractional_isis_borders_clip_before_the_meridian_wrap(self):
        # The projected globe fills seven of eight columns. Only half of
        # each outer pixel is in bounds. Values increase towards the east.
        data = np.tile(np.arange(1, 9), (4, 1))
        levels, coverage = reduce_grid(data, 180, 0, 4, pixels_per_degree=7 / 360)
        expected = np.array([5 * 4 + 6 * 3, 6 + 7 * 4 + 8 * 2,
                             1 * 2 + 2 * 4 + 3, 3 * 3 + 4 * 4]) / 7
        np.testing.assert_allclose(levels, np.tile(expected, (2, 1)))
        np.testing.assert_array_equal(coverage, 1)
        data[:, 0] = 0
        _, coverage = reduce_grid(data, 180, 0, 4, pixels_per_degree=7 / 360)
        np.testing.assert_allclose(coverage[:, 2], 5 / 7)
        with self.assertRaisesRegex(ValueError, "full pixel grid"):
            reduce_grid(data, 180, 0, 4, pixels_per_degree=9 / 360)

    def test_shared_masks_require_the_same_shape_and_boolean_values(self):
        data = np.ones((4, 8))
        for mask in (np.ones((4, 1), dtype=bool), np.ones_like(data)):
            with self.assertRaisesRegex(ValueError, "boolean mask"):
                reduce_grid(data, 0, -1, 8, mask=mask)

    def test_cached_range_checks_the_exact_member(self):
        url = "https://example.org/maps.zip"
        digest = hashlib.sha256(b"abc").hexdigest()
        with tempfile.TemporaryDirectory() as folder:
            cache = Path(folder)
            member = cache / "maps.zip.1-3"
            member.write_bytes(b"abc")
            self.assertEqual(source_path(cache, url, digest, False, byte_range=(1, 3)), member)
            with self.assertRaises(FileNotFoundError):
                source_path(cache, url, digest, False)
            member.write_bytes(b"bad")
            with self.assertRaisesRegex(ValueError, "SHA-256"):
                source_path(cache, url, digest, False, byte_range=(1, 3))

    def test_partial_pixels_rotate_across_zero_without_diluting_valid_area(self):
        # The first 60 degrees of a source centered on 180 E are east of
        # Greenwich. The polar third in colatitude has half a hemisphere's area.
        field = np.full((3, 6), -999)
        field[0, 0], field[-1, -1] = 42, -17
        heights, coverage = reduce_grid(field, 180, -999, 4)
        np.testing.assert_allclose(heights, [[0, 0, 42, 0], [0, -17, 0, 0]])
        np.testing.assert_allclose(coverage, [[0, 0, 1/3, 0], [0, 1/3, 0, 0]])

    def test_pole_nodes_and_periodic_half_cell(self):
        source = np.array([[0, 0, 0, 0], [0, 10, 20, 30], [20, 20, 20, 20]])
        heights, coverage = reduce_grid(source, 0, -999, 4, nodes=True)
        equator = np.array([5, 15, 25, 15]) / np.sqrt(2)
        np.testing.assert_allclose(heights[0], equator)
        np.testing.assert_allclose(heights[1], equator + (1 - 1 / np.sqrt(2)) * 20)
        np.testing.assert_array_equal(coverage, 1)

    def test_small_holes_taper_at_meridian_and_pole(self):
        valid = np.ones((24, 48))
        valid[12, 0] = valid[0, 0] = 0
        weight = taper(valid)
        self.assertEqual(weight[12, 0], 0)
        self.assertEqual(weight[12, -1], weight[12, 1])
        self.assertEqual(weight[0, 24], weight[12, 1])
        self.assertTrue(np.all(np.diff(weight[12, :7]) > 0))
        self.assertEqual(weight[12, 6], 1)
        dem = np.where(valid > 0, 100.0, np.nan)
        estimated = np.full_like(dem, -50.0)
        photo_area = np.ones_like(valid)
        photo_area[0, 0] = 0
        heights, support = blend(dem, valid, estimated, photo_area)
        self.assertEqual(support[0, 0], 0)
        self.assertEqual(heights[0, 0], 0)
        np.testing.assert_allclose(heights[12], -50 + 150 * weight[12])
        np.testing.assert_array_equal(support[12], 1)


if __name__ == "__main__":
    unittest.main()
