"""Offline checks for the reflectance source decoders."""

import hashlib
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from urllib.parse import urlsplit
import zipfile

import numpy as np
from PIL import Image

import reflectance


class ReflectanceTests(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.cache = Path(folder.name)

    def source(self, world, shape=(2, 4)):
        url, _, _ = reflectance.SOURCES[world]
        path = self.cache / Path(urlsplit(url).path).name
        if world == "mercury":
            start, end = reflectance.MERCURY_RANGE
            path = path.with_name(f"{path.name}.{start}-{end}")
        return url, path, shape

    def read(self, world, source, width):
        url, path, shape = source
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        with patch.dict(reflectance.SOURCES, {world: (url, digest, shape)}):
            values, coverage = reflectance.read(world, width, self.cache, False)
        self.assertEqual(values.dtype, np.float64)
        self.assertEqual(coverage.dtype, np.float64)
        return values, coverage

    def test_earth_preserves_channel_values_and_registration(self):
        source = self.source("earth")
        pixels = np.zeros((2, 4, 3), dtype=np.uint8)
        pixels[0, 1] = [132, 224, 60]
        pixels[1, 3] = [16, 32, 64]
        Image.fromarray(pixels).save(source[1])
        values, coverage = self.read("earth", source, 4)
        np.testing.assert_allclose(values, pixels / 255)
        np.testing.assert_array_equal(coverage, np.ones((2, 4)))

    def test_moon_linearizes_before_averaging_luminance(self):
        source = self.source("moon")
        pixels = np.array([[[255, 0, 0], [0, 0, 0], [0, 8, 0], [0, 0, 128]]] * 2, dtype=np.uint8)
        Image.fromarray(pixels).save(source[1])
        values, coverage = self.read("moon", source, 2)
        faint_green = (8 / 255 / 12.92) * 0.7152
        medium_blue = ((128 / 255 + 0.055) / 1.055)**2.4 * 0.0722
        np.testing.assert_allclose(values, [[0.2126 / 2, (faint_green + medium_blue) / 2]])
        np.testing.assert_array_equal(coverage, [[1, 1]])

    def test_mars_removes_floor_before_averaging(self):
        source = self.source("mars")
        np.array([[0.06, 0.19, 0.06, 0.0600005]] * 2, dtype="<f4").tofile(source[1])
        values, coverage = self.read("mars", source, 2)
        np.testing.assert_allclose(values, [[0.5, 0]])
        np.testing.assert_array_equal(coverage, [[0.5, 0]])

    def test_mercury_uses_nonzero_pixels_in_range(self):
        source = self.source("mercury")
        np.array([[0, 128, 64, 255]] * 2, dtype="u1").tofile(source[1])
        values, coverage = self.read("mercury", source, 2)
        np.testing.assert_allclose(values, [[128 / 255, (64 + 255) / 510]])
        np.testing.assert_array_equal(coverage, [[0.5, 1]])

    def test_enceladus_excludes_nan_and_clips_finite_values(self):
        source = self.source("enceladus")
        pixels = np.array([[np.nan, 0.375, -0.25, 1.25]] * 2, dtype=">f4")
        with zipfile.ZipFile(source[1], "w") as archive:
            archive.writestr(reflectance.ENCELADUS_MEMBER, pixels.tobytes())
        values, coverage = self.read("enceladus", source, 2)
        np.testing.assert_allclose(values, [[0.375, 0.5]])
        np.testing.assert_array_equal(coverage, [[0.5, 1]])


if __name__ == "__main__":
    unittest.main()
