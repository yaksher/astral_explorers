"""Independent format checks for tools/terrain/atlas.py."""

from pathlib import Path
from tempfile import TemporaryDirectory
import struct
import unittest

import numpy as np

from atlas import write_atlas


class Atlas(unittest.TestCase):
    def bake(self, data, coverage=None):
        with TemporaryDirectory() as scratch:
            output = Path(scratch) / "test.dem"
            write_atlas(output, data, coverage)
            return output.read_bytes()

    def test_signed_metres_and_level_layout(self):
        data = np.full((16, 32), -50317.0)
        data[8:] = 29000.0
        result = self.bake(data, np.ones_like(data))
        self.assertEqual(struct.unpack("<4sHHf", result[:12]), (b"DEM\x01", 32, 0, 2.0))
        self.assertEqual(len(result), 12 + (32**2 + 16**2 + 8**2))
        offset = 12
        for width in (32, 16, 8):
            n = width**2
            decoded = np.frombuffer(result[offset:offset+n], "<i2").reshape(-1, width) * 2.0
            self.assertLessEqual(np.abs(decoded[:width // 4] + 50317).max(), 1)
            self.assertTrue((decoded[width // 4:] == 29000).all())
            offset += n

    def test_longitude_wrap_and_area_conservation(self):
        values = np.zeros((32, 64))
        values[0:12, -1] = 4096
        result = self.bake(values)
        scale, = struct.unpack("<f", result[8:12])
        expected = (1 - np.cos(np.pi * 12 / 32)) * 4096 / (2 * 64)
        offset = 12
        for width in (64, 32, 16, 8):
            n = width**2
            grid = np.frombuffer(result[offset:offset+n], "<i2").reshape(-1, width) * scale
            self.assertEqual(np.ptp(grid[0]), 0.)
            self.assertGreater(grid[1, 0], 0.)
            band_area = -np.diff(np.cos(np.linspace(0, np.pi, len(grid) + 1)))
            self.assertAlmostEqual(np.average(grid.mean(axis=1), weights=band_area),
                                   expected, delta=scale / 2)
            offset += n

    def test_masks_do_not_invent_a_cliff_at_the_nodata_value(self):
        valid = np.zeros((16, 32))
        valid[:, :9] = 1
        data = np.where(valid, -768.0, np.nan)
        result = self.bake(data, valid)
        count = 16 * 32 + 8 * 16 + 4 * 8
        self.assertEqual(len(result), 12 + count * 3)
        self.assertEqual(struct.unpack("<H", result[6:8])[0], 1)
        scale, = struct.unpack("<f", result[8:12])
        h = np.frombuffer(result, "<i2", count, 12) * scale
        w = np.frombuffer(result, "u1", count, 12 + 2 * count) / 255
        self.assertTrue(np.any((w > 0) & (w < 1)))
        self.assertLessEqual(np.abs(h + w * 768).max(), 768 / 510 + scale / 2)

    def test_reject_malformed_sources(self):
        for data, mask in [
            (np.zeros((2, 4)), None),
            (np.zeros((6, 12)), None),
            (np.zeros((16, 16)), None),
            (np.full((4, 8), np.nan), None),
            (np.zeros((4, 8)), np.zeros((8, 16))),
            (np.zeros((4, 8)), np.zeros((4, 8))),
            (np.zeros((4, 8)), np.full((4, 8), 1.5)),
        ]:
            with self.assertRaises(ValueError):
                self.bake(data, mask)


if __name__ == "__main__":
    unittest.main()
