"""Offline tests for the two equatorial lunar height tiles."""

import math
from pathlib import Path
import struct
from tempfile import TemporaryDirectory
import unittest
import zlib

import numpy as np

from lunar import ROOT, RADIUS, Tile, compare, ray_block, repair


class LunarTile(unittest.TestCase):
    def test_stereo_component_rows_reset_and_negative_deltas_wrap(self):
        xyz = np.array([[[3, 4, 0], [-1, 2, 2]], [[-2, 0, 0], [0, -4, 3]]], dtype="<f4")
        words = xyz.view("<u4")
        encoded = words.copy()
        encoded[:, 1:] = words[:, 1:] - words[:, :-1]
        decoded = ray_block(zlib.compress(encoded.tobytes()), 2)
        np.testing.assert_array_equal(decoded, [[5, 3], [2, 5]])

    def test_gap_repair_preserves_inclined_plane_and_never_uses_nulls(self):
        y, x = np.mgrid[:16, :16]
        expected = 8. * x - 4. * y - 30.
        holes = np.zeros(x.shape, dtype=bool)
        holes[4:8, 7:12] = True
        holes[13, 13] = True
        raw = np.where(holes, -32767, expected)
        result = repair(raw, holes)
        np.testing.assert_array_equal(result[~holes], expected[~holes])
        np.testing.assert_allclose(result, expected, rtol=0, atol=1e-6)
        holes[0, 0] = True
        with self.assertRaises(ValueError):
            repair(raw, holes)
        holes[0, 0] = False
        holes[1:10, 1:10] = True
        with self.assertRaises(ValueError):
            repair(raw, holes)

    def test_crop_registration_and_resampling_ignore_missing_contributors(self):
        y, x = np.mgrid[:96, :128]
        base = Tile(32. * x - 17. * y, -.7, .04, 19.)
        child = base.crop(60, 32, 32)
        self.assertAlmostEqual(child.east, base.east - 32 * 19 / RADIUS)
        self.assertAlmostEqual(child.north, base.north - 12 * 19 / RADIUS)
        shifted = Tile(child.height + 7.5, child.east + 9.5 / RADIUS,
                       child.north - 9.5 / RADIUS, child.step)
        base.height[60, 32] = -32767
        n, p50, p95 = compare(shifted, base)
        self.assertEqual(n, 32**2 - 4)
        self.assertLess(max(p50, p95), 1e-7)
        with self.assertRaises(ValueError):
            base.crop(2, 2, 16)

    def test_mips_use_area_without_wrap_or_double_quantization(self):
        with TemporaryDirectory() as tmp:
            p = Path(tmp) / "grid.tile"
            y, x = np.mgrid[:64, :64]
            height = 10.21 * y - 4.18 * x - 51.35
            Tile(height, -.3, .6, 550.).write(p)
            wire = p.read_bytes()
            magic, size, last, scale, east, north, step = struct.unpack("<4sHH4d", wire[:40])
            self.assertEqual((magic, size, last, east, north, step), (b"TIL\1", 64, 16, -.3, .6, 550.))
            samples = np.frombuffer(wire, "<i2", offset=40) * scale
            self.assertEqual(len(samples), 64**2 + 32**2 + 16**2)
            weights = np.cos(.6 - (np.arange(64) + .5 - 32) * 550 / RADIUS)
            for row, col in [(0, 0), (1, 15), (15, 15)]:
                tile = height[4*row:4*row+4, 4*col:4*col+4]
                avg = np.average(tile.mean(axis=1), weights=weights[4*row:4*row+4])
                self.assertAlmostEqual(samples[-256 + row*16 + col], round(avg / scale) * scale)
            for bad in (height[:, :32], np.full((32, 32), -32767.), np.full((32, 32), np.nan)):
                with self.assertRaises(ValueError):
                    Tile(bad, 0, 0, 10.).write(p)

    def test_published_site_is_registered_on_both_pyramids(self):
        for tile, expected, step in [("region", 611.75, 59.225294), ("descent", 605.4375, 18.993832)]:
            raw = (ROOT / f"content/terrain/lunar-{tile}.tile").read_bytes()
            magic, w, last, scale, east, north, spacing = struct.unpack("<4sHH4d", raw[:40])
            self.assertEqual((magic, w, last), (b"TIL\1", 1024, 16))
            self.assertAlmostEqual(spacing, step, places=5)
            data = np.frombuffer(raw, "<i2", offset=40) * scale
            self.assertEqual(len(data), sum((w >> i)**2 for i in range(7)))
            posts = data[:w*w].reshape(w, w)
            x = (math.radians(-98.21458938) - east) * RADIUS / spacing + w / 2
            y = (north - math.radians(-.003775325)) * RADIUS / spacing + w / 2
            self.assertEqual(posts[int(y), int(x)], expected)
            for axis in (0, 1):
                self.assertLess(np.abs(np.diff(posts, axis=axis)).max(), 1.1 * spacing)


if __name__ == "__main__":
    unittest.main()
