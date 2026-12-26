"""Independent checks for packed DEM summary statistics."""

import math
import struct
import unittest

from stats import atlas_stats, world_radii


def fixture(mask=None):
    # Width 8 has a single 8 x 4 level.
    heights = [-10, 3] + [0] * 30
    return (struct.pack("<4sHHf", b"DEM\x01", 8, int(mask is not None), 2.0)
            + struct.pack("<32h", *heights) + (bytes(mask) if mask is not None else b""))


class Stats(unittest.TestCase):
    def test_global(self):
        self.assertEqual(atlas_stats(fixture()), (8, 4, -20, 6, 100))

    def test_spherical_support(self):
        # A complete polar row covers less area than an equatorial row.
        polar = atlas_stats(fixture([255] * 8 + [0] * 24))[-1]
        equatorial = atlas_stats(fixture([0] * 8 + [255] * 8 + [0] * 16))[-1]
        self.assertAlmostEqual(polar, 50 * (1 - math.cos(math.pi / 4)))
        self.assertAlmostEqual(equatorial, 50 * math.cos(math.pi / 4))
        half = atlas_stats(fixture([128] * 32))[-1]
        self.assertAlmostEqual(half, 100 * 128 / 255)

    def test_finest_level_excludes_coarse_extrema_and_masks(self):
        heights = [2] * 128 + [6] * 32
        mask = bytes([255] * 128 + [0] * 32)
        data = struct.pack("<4sHHf160h", b"DEM\x01", 16, 1, 0.5, *heights) + mask
        self.assertEqual(atlas_stats(data), (16, 8, 1, 1, 100))

    def test_invalid_files(self):
        data = fixture()
        for invalid in (b"", data[:-1], data + b"x", b"BAD!" + data[4:],
                        struct.pack("<4sHHf", b"DEM\x01", 7, 0, 2) + data[12:],
                        struct.pack("<4sHHf", b"DEM\x01", 8, 2, 2) + data[12:],
                        struct.pack("<4sHHf", b"DEM\x01", 8, 0, 3) + data[12:]):
            with self.subTest(invalid=invalid[:12]), self.assertRaises(ValueError):
                atlas_stats(invalid)

    def test_world_catalog(self):
        source = "\nsystem! {\n    Earth {\n        radius_km: 6371.0084,\n    }\n}\n"
        self.assertEqual(world_radii(source), {"earth": ("Earth", 6371.0084)})
        with self.assertRaises(ValueError):
            world_radii("")


if __name__ == "__main__":
    unittest.main()
