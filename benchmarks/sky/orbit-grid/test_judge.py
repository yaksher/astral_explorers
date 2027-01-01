"""Synthetic checks for the independent measurements. No GPU required."""
from pathlib import Path
import struct
import tempfile
import unittest
import zlib

import numpy as np
from PIL import Image

from frames import CASES, check_packet
from judge import BOX, compare, motion, orientation, peak, screen, tilted_peak


class GridChecks(unittest.TestCase):
    def test_crop_inventory(self):
        self.assertEqual(set(BOX), set(CASES))
        self.assertEqual(len(CASES), 40)
        for key, (l, t, r, b) in BOX.items():
            w, h = (3456, 2234) if CASES[key][2] else (1440, 900)
            self.assertTrue(0 <= l < r <= w and 0 <= t < b <= h)
            self.assertGreaterEqual(min(r-l, b-t), 66)

    def test_flat_and_periodic(self):
        flat = screen(np.ones((128, 128)))
        self.assertEqual(flat.pop("mean"), 1)
        self.assertFalse(any(flat.values()))
        _, x = np.mgrid[:128, :256]
        for period in (2., 3., 4.):
            # A difference whose square oscillates once per period.
            a = np.cumsum(np.cos(np.pi*x/period), axis=1)
            strength, pitch, local = peak(a, 1, 1)
            self.assertAlmostEqual(pitch, period, delta=.002)
            self.assertGreater(min(strength, local), .48)

    def test_rotated_grid_evades_row_averaging(self):
        y, x = np.mgrid[:256, :256]
        a = np.cos(np.pi*(20*x + 3*y)/64)
        self.assertLess(peak(a, 1, 2)[0], 1.e-6)
        strength, angle = tilted_peak(a, 1, 2)
        self.assertAlmostEqual(strength, .5, delta=.001)
        self.assertAlmostEqual(angle, np.degrees(np.arctan2(3, 20)), delta=.01)
        m2, _, ridge = orientation(a)
        self.assertGreater(m2, .99)
        self.assertAlmostEqual(ridge, angle-90., delta=.1)

    def test_one_pixel_camera_shift(self):
        s = np.zeros(92)
        s[:3] = (100, 100, 2)
        s[16:19] = (50, 50, 80)
        s[19:28] = np.eye(3).ravel()
        s[37:39] = (6_551_000, 6_371_000)
        dest = s.copy()
        dest[16] += 1
        a = np.arange(10000).reshape(100, 100)
        result = motion(a, np.roll(a, 1, axis=1), s, dest, (10, 10, 90, 90))
        self.assertAlmostEqual(result["shift"], 1)
        self.assertAlmostEqual(result["still_rms"], 1)
        self.assertLess(result["tracked_rms"], 1.e-7)

    def test_wrong_packet_and_changed_pixel(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "orbit.kfr"
            raw = bytearray(404)
            struct.pack_into("<4sII", raw, 0, b"KFR\x19", 1440, 900)
            struct.pack_into("<f", raw, 36+2*4, 1.)
            struct.pack_into("<f", raw, 36+18*4, 2.)
            path.write_bytes(raw + struct.pack("<I", zlib.crc32(raw)))
            check_packet(path, "orbit")
            for key in ("orbit-fast", "orbit-panel", "globe"):
                with self.assertRaises(ValueError):
                    check_packet(path, key)
            path.write_bytes(path.read_bytes()[:-1])
            with self.assertRaises(ValueError):
                check_packet(path, "orbit")
            ref = path.with_suffix(".png")
            image = Image.new("RGB", (1440, 900))
            image.save(ref)
            image.putpixel((1400, 880), (0, 1, 1))
            diff = compare("orbit", ref, image, path.parent)
            self.assertEqual((diff["changed"], diff["above_one"], diff["max_rgb"]), (1, 0, 1))


if __name__ == "__main__":
    unittest.main()
