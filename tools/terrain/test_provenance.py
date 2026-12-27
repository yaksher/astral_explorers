"""Offline checks for archived per-source terrain contribution planes."""

from hashlib import sha256
from pathlib import Path
import struct
import unittest
from zipfile import ZipFile

import numpy as np

from atlas import mips
from provenance import pack, read_weights


ROOT = Path(__file__).resolve().parents[2] / "content/terrain"
# Broad bounds in percent of spherical area, from the survey descriptions.
BOUNDS = {
    "io": (40, 46), "europa": (0.02, 1), "ganymede": (3, 6),
    "callisto": (0.04, 0.3), "titan": (12, 15), "iapetus": (11, 14),
    "miranda": (30, 40), "titania": (20, 30), "triton": (8, 16),
    "pluto": (38, 50), "charon": (38, 50),
}


def area_mean(grid):
    """Mean over equal-angle cells weighted by their spherical area."""
    rows = len(grid)
    weights = -np.diff(np.cos(np.pi * np.arange(rows + 1) / rows))
    return np.average(grid.mean(axis=1), weights=weights)


def grids(data, width):
    """Read concatenated north-up byte planes through the last 8-column mip."""
    result = []
    offset = 0
    while width >= 8:
        count = width * width // 2
        result.append(np.frombuffer(data, dtype="u1", count=count, offset=offset)
                      .reshape(width // 2, width))
        offset += count
        width //= 2
    if offset != len(data):
        raise ValueError("Unexpected plane length")
    return result


def dem(name):
    data = (ROOT / f"{name}.dem").read_bytes()
    magic, width, flags, scale = struct.unpack_from("<4sHHf", data)
    if magic != b"DEM\x01" or flags not in (0, 1):
        raise ValueError("Unexpected DEM header")
    count = sum(w * w // 2 for w in (width >> i for i in range(width.bit_length() - 3)))
    if len(data) != 12 + count * (2 + flags):
        raise ValueError("Unexpected DEM length")
    heights = np.frombuffer(data, "<i2", count=count, offset=12).astype(float) * scale
    support = (data[12 + 2 * count:] if flags else bytes([255]) * count)
    return width, scale, grids(support, width), heights[:width * width // 2].reshape(width // 2, width)


class Provenance(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.planes = {}
        with ZipFile(ROOT / "provenance.zip") as archive:
            names = archive.namelist()
            expected = {f"{name}.weights" for name in BOUNDS}
            if set(names) != expected or len(names) != len(expected):
                raise ValueError("Unexpected or repeated provenance members")
            for name in BOUNDS:
                width, scale, support, heights = dem(name)
                length = sum(grid.size for grid in support)
                info = archive.getinfo(f"{name}.weights")
                dem_hash = sha256((ROOT / f"{name}.dem").read_bytes()).hexdigest()
                if info.comment != dem_hash.encode("ascii"):
                    raise ValueError(f"{name}: provenance does not match DEM")
                data = archive.read(info)
                count = {"iapetus": 2, "titan": 2, "ganymede": 3}.get(name, 1)
                if len(data) != count * length:
                    raise ValueError(f"{name}: incorrect provenance length")
                planes = [grids(data[i * length:(i + 1) * length], width)
                          for i in range(count)]
                cls.planes[name] = width, scale, support, heights, planes

    def test_rounding_conserves_the_packed_total(self):
        dem = struct.pack("<4sHHf", b"DEM\x01", 8, 1, 1.0) + bytes(64) + bytes([255]) * 32
        half = np.full((4, 8), .5)
        weights = np.frombuffer(pack(dem, [half, half]), "u1").reshape(2, 32)
        # Both exact halves round up at the poles. Interior box integrals
        # can fall just below 127.5 through floating-point cancellation.
        np.testing.assert_array_equal(weights[:, 0], [128, 127])
        self.assertTrue(np.all((weights >= 127) & (weights <= 128)))
        self.assertTrue(np.all(weights.sum(axis=0) <= 255))
        with self.assertRaisesRegex(ValueError, "exceed"):
            pack(dem, [half, half + 0.01])
        with self.assertRaisesRegex(ValueError, "Invalid source"):
            pack(dem, [np.full((4, 8), np.nan)])

    def test_supplement_is_bound_to_the_actual_grid(self):
        data = bytearray((ROOT / "io.dem").read_bytes())
        self.assertTrue(read_weights("io", data))
        data[12] ^= 1
        with self.assertRaisesRegex(ValueError, "Rebuild provenance"):
            read_weights("io", data)

    def test_support_and_area(self):
        for name, (_, _, support, _, planes) in self.planes.items():
            with self.subTest(body=name):
                for level, valid in enumerate(support):
                    combined = sum(plane[level].astype(np.uint16) for plane in planes)
                    self.assertTrue(np.all(combined <= valid), f"{name} mip {level}")
                primary = planes[0][0].astype(float)
                if name == "titan":
                    primary += planes[1][0]
                percent = area_mean(primary / 255) * 100
                low, high = BOUNDS[name]
                self.assertGreaterEqual(percent, low)
                self.assertLessEqual(percent, high)
                if name == "iapetus":
                    interpolated = area_mean(planes[1][0] / 255) * 100
                    self.assertGreater(interpolated, 5)
                    self.assertLess(interpolated, 30)
                if name == "titan":
                    self.assertTrue(np.all(support[0] == 255))
                    for plane in planes:
                        self.assertGreater(area_mean(plane[0] / 255) * 100, 3)

    def test_poles_and_latitude_strip_conservation(self):
        for name, (_, _, _, _, planes) in self.planes.items():
            for source, levels in enumerate(planes):
                for level, grid in enumerate(levels):
                    with self.subTest(body=name, source=source, mip=level):
                        self.assertEqual(np.ptp(grid[0]), 0)
                        self.assertEqual(np.ptp(grid[-1]), 0)
                        if level == 0:
                            continue
                        fine = levels[level - 1].astype(float)
                        rows = len(fine)
                        weights = -np.diff(np.cos(np.pi * np.arange(rows + 1) / rows))
                        expected = ((fine.mean(axis=1) * weights).reshape(-1, 2).sum(axis=1)
                                    / weights.reshape(-1, 2).sum(axis=1))
                        # Each level is rounded separately to the nearest byte.
                        self.assertLessEqual(np.max(abs(grid.mean(axis=1) - expected)), 1.00001)

    def test_ganymede_stereo_replaces_only_the_photo_share(self):
        width, scale, _, heights, planes = self.planes["ganymede"]
        local, direct, infill = planes
        with np.load(ROOT / "ganymede-stereo.npz") as source:
            known = source["support"] > 0
            stereo = source["heights_m"].astype(float)
        self.assertEqual(known.shape, (width // 2, width))
        patch = np.zeros_like(known)
        for dy in range(-6, 7):
            for dx in range(-6 + abs(dy), 7 - abs(dy)):
                patch |= np.roll(known, (dy, dx), axis=(0, 1))
        self.assertEqual(patch.sum(), 27294)
        for observed, expected in ((direct, known), (infill, patch & ~known)):
            for i, upper in enumerate(mips(expected.astype(float))):
                # A pre-existing model can only decrease the stereo share.
                self.assertTrue(np.all(observed[i] <= 255 * upper + .50001))
                lower = 255 * upper - local[i].astype(float)
                self.assertTrue(np.all(observed[i] >= lower - 2.00001))
        self.assertAlmostEqual(100 * area_mean(direct[0] / 255), 4.744, places=2)
        self.assertAlmostEqual(100 * area_mean(infill[0] / 255), 2.155, places=2)
        # Check the interior of the stereo footprint before the shader adds detail.
        pure = (next(mips(known.astype(float))) > 1 - 1e-9) & (local[0] == 0)
        pure &= ~np.roll(local[0] > 0, 1, 1) & ~np.roll(local[0] > 0, -1, 1)
        self.assertGreater(pure.sum(), 10000)
        fixed = next(mips(stereo))
        self.assertLessEqual(np.max(abs(heights[pure] - fixed[pure])), scale / 2 + 1e-8)

    def test_iapetus_stereo_matches_checked_in_grid(self):
        width, scale, _, heights, planes = self.planes["iapetus"]
        with np.load(ROOT / "iapetus-stereo.npz", allow_pickle=False) as source:
            stereo = source["heights_m"].astype(float)
            known = source["support"] > 0
        self.assertEqual(known.shape, (width // 2, width))
        self.assertGreater(known.sum(), 50000)
        # The atlas filter projects the original binary mask into each mip.
        for level, expected in enumerate(mips(known.astype(float))):
            actual = planes[0][level].astype(float) / 255
            self.assertLessEqual(np.max(abs(actual - expected)), 0.50001 / 255)
        # Independently construct the ten-cell Manhattan interpolation band.
        patch = np.zeros_like(known)
        for dy in range(-10, 11):
            for dx in range(-10 + abs(dy), 11 - abs(dy)):
                patch |= np.roll(known, (dy, dx), axis=(0, 1))
        for level, expected in enumerate(mips((patch & ~known).astype(float))):
            actual = planes[1][level].astype(float) / 255
            # The packer may trim one byte when independently rounded shares
            # exceed the rounded DEM support.
            self.assertLessEqual(np.max(abs(actual - expected)), 1.50001 / 255)
        fixed = next(mips(np.where(known, stereo, 0)))
        complete = next(mips(known.astype(float))) > 1 - 1e-9
        self.assertGreater(complete.sum(), 10000)
        self.assertLessEqual(np.max(abs(heights[complete] - fixed[complete])), scale / 2 + 1e-8)


if __name__ == "__main__":
    unittest.main()
