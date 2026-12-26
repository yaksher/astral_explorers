"""Small offline checks for Earth material generation."""

import unittest

import numpy as np

import earth
from materials import HEADER, TERRAIN


class EarthTests(unittest.TestCase):
    def test_spherical_weights(self):
        x = earth.weights(6, 3).toarray()
        np.testing.assert_allclose(x, np.repeat(np.eye(3), 2, axis=1) / 2)
        y = earth.weights(4, 2, latitude=True).toarray()
        expected = np.diff(-np.cos(np.pi * np.arange(5) / 4))
        np.testing.assert_allclose(y[0, :2], expected[:2], atol=1e-7)
        np.testing.assert_allclose(y[1, 2:], expected[2:], atol=1e-7)
        for latitude in (False, True):
            w = earth.weights(7, 5, latitude).toarray()
            np.testing.assert_allclose(w.sum(axis=1), 1, atol=1e-7)
            self.assertTrue((w >= 0).all())

    def test_channel_registration(self):
        rgb = np.arange(4 * 8 * 3, dtype=np.float32).reshape(4, 8, 3)
        np.testing.assert_allclose(reduce := earth.reduce_channels(rgb, 8), rgb)
        self.assertEqual(reduce.shape, rgb.shape)
        expected = np.stack([
            earth.weights(4, 2, True).toarray() @ rgb[:, :, k]
            @ earth.weights(8, 4).toarray().T
            for k in range(3)
        ], axis=2)
        np.testing.assert_allclose(earth.reduce_channels(rgb, 4), expected, atol=1e-5)

    def test_fractional_coast_mixes_once(self):
        bed = np.zeros((4, 8), dtype=np.float32)
        land = np.ones_like(bed)
        land[:, :2] = 0
        land[:, 2:4] = .5
        water = np.array([.007, .02, .067], dtype=np.float32)
        dry = np.array([.03, .03, .03], dtype=np.float32)
        rgb = land[:, :, None] * dry + (1 - land[:, :, None]) * water
        result = earth.finish(rgb, land, bed)
        # The mosaic already contains fractional water; mix it only once.
        np.testing.assert_allclose(
            result[:, 2:4], (result[:, :2] + result[:, 4:6]) / 2, atol=1e-5
        )

    def test_constant_residual_chroma_roundtrip(self):
        land = np.linspace(0, 1, 32, dtype=np.float32).reshape(4, 8)
        y = np.full_like(land, .45)
        co = .03 + .18 * land - .125
        cg = .01 + .04 * land - .014
        rgb = np.stack((y - cg + co, y + cg, y - cg - co), axis=2)
        detail, encoded = earth.planes(rgb, land)
        residual = (encoded - 128 / 255) / 1.5
        # Constant residuals survive reduction; recover on the full grid.
        np.testing.assert_allclose(residual, np.broadcast_to([.03, .01], residual.shape), atol=1e-6)
        co = residual[0, 0, 0] + .18 * detail[:, :, 1] - .125
        cg = residual[0, 0, 1] + .04 * detail[:, :, 1] - .014
        y = detail[:, :, 0]
        decoded = np.stack((y - cg + co, y + cg, y - cg - co), axis=2)
        np.testing.assert_allclose(decoded, rgb, atol=1e-6)

    def test_depth_and_relief_response(self):
        rgb = np.full((8, 16, 3), .35, dtype=np.float32)
        land = np.zeros((8, 16), dtype=np.float32)
        bed = np.full_like(land, -4000)
        deep = earth.finish(rgb, land, bed)
        shallow = earth.finish(rgb, land, np.zeros_like(bed))
        self.assertGreater(float(shallow[:, :, 1].mean()), float(deep[:, :, 1].mean()))
        land[:] = 1
        flat = earth.finish(rgb, land, np.zeros_like(bed))
        ridge = bed.copy()
        ridge[:, 7:9] = 4000
        relief = earth.finish(rgb, land, ridge)
        self.assertGreater(float(relief[:, 7:9].mean()), float(flat[:, 7:9].mean()))
        self.assertTrue(np.isfinite(relief).all())


class EarthRasterTests(unittest.TestCase):
    @staticmethod
    def levels(name, width):
        data = (TERRAIN / name).read_bytes()
        magic, stored_width, channels = HEADER.unpack_from(data)
        if (magic, stored_width, channels) != (b"ALB\x01", width, 2):
            raise ValueError("Unexpected Earth raster header")
        offset = HEADER.size
        result = []
        while width >= 8:
            size = width * (width // 2) * channels
            level = np.frombuffer(data, dtype=np.uint8, count=size, offset=offset)
            result.append(level.reshape(width // 2, width, channels))
            offset += size
            width //= 2
        if offset != len(data):
            raise ValueError("Unexpected Earth raster length")
        return result

    def test_mips_and_poles(self):
        detail = self.levels("earth.alb", earth.WIDTH)
        chroma = self.levels("earth.chroma", earth.WIDTH // 2)
        self.assertEqual(len(detail), len(chroma) + 1)
        for fine, coarse in zip(detail, chroma):
            self.assertEqual(fine.shape[:2], tuple(2 * n for n in coarse.shape[:2]))
        for level in chroma:
            for pole in (level[0], level[-1]):
                self.assertTrue(np.all(pole == pole[0]))

    def test_registered_surface_samples(self):
        detail = self.levels("earth.alb", earth.WIDTH)[0]
        chroma = self.levels("earth.chroma", earth.WIDTH // 2)[0]

        def sample(lat, lon):
            h, w = detail.shape[:2]
            x, y = int((lon + 180) / 360 * w), int((90 - lat) / 180 * h)
            lum, mask = detail[y, x].astype(float) / 255
            h, w = chroma.shape[:2]
            u, v = (lon + 180) / 360 * w - .5, (90 - lat) / 180 * h - .5
            i, j = int(np.floor(u)), int(np.floor(v))
            tx, ty = u - i, v - j
            color = sum(chroma[min(h - 1, max(0, yy)), xx % w].astype(float) * wx * wy
                        for yy, wy in ((j, 1 - ty), (j + 1, ty))
                        for xx, wx in ((i, 1 - tx), (i + 1, tx)))
            co, cg = (color / 255 - 128 / 255) / 1.5
            co += .18 * mask - .125
            cg += .04 * mask - .014
            return mask, np.array([lum - cg + co, lum + cg, lum - cg - co])

        ocean, rgb = sample(0, -140)
        self.assertEqual(ocean, 0)
        self.assertGreater(rgb[2], rgb[1] + .06)
        lake, rgb = sample(-1, 33)
        self.assertEqual(lake, 0)
        self.assertGreater(rgb[2], rgb[0] + .2)
        coast, _ = sample(37.8, -122.5)
        self.assertTrue(0 < coast < 1)
        desert, sand = sample(23, 13)
        forest, green = sample(-4, -63)
        self.assertEqual((desert, forest), (1, 1))
        self.assertGreater(sand[0], sand[1] + .08)
        self.assertGreater(green[1], green[0] + .04)
        ice, white = sample(72, -40)
        self.assertEqual(ice, 1)
        self.assertTrue(np.all(white > .85))
        basin, dry = sample(36.2, -116.8)
        self.assertEqual(basin, 1)
        self.assertGreater(dry[0], dry[2] + .08)


if __name__ == "__main__":
    unittest.main()
