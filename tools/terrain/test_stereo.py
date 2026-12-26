"""Stereo on synthetic terrain with independent projection and occlusion."""
import unittest

import numpy as np
from scipy.ndimage import gaussian_filter, map_coordinates

from stereo import recover


class StereoTests(unittest.TestCase):
    def setUp(self):
        self.y, self.x = np.indices((54, 88), dtype=float)
        self.grid = np.stack((self.x, -self.y, np.zeros_like(self.x)), axis=-1)
        self.up = [0, 0, 1]
        self.levels = np.arange(-8, 10, dtype=float)
        self.cameras = np.array([[[1, 0, slope, 0], [0, -1, 0, 0], [0, 0, 0, 1]]
                                 for slope in (-.5, .5)])
        noise = np.random.default_rng(82).random(self.x.shape)
        self.texture = gaussian_filter(noise, .75)

    def test_two_terraces_and_exposure_change(self):
        # Parallel views shift a +4 m terrace by ±2 pixels. The second
        # terrace is below the reference plane, reversing the disparity.
        expected = np.where(self.y < 26, 4., -2.)
        left, right = (map_coordinates(self.texture, [self.y, self.x + sign * expected / 2],
                                       order=1, cval=np.nan) for sign in (1, -1))
        right = .6 * right + .19
        right[8:17, 46:56] = np.nan
        h, mask, quality = recover(left, right, self.cameras, self.grid, self.up, self.levels)
        self.assertTrue(np.array_equal(np.isfinite(h), mask))
        self.assertFalse(mask[10:14, 46:51].any())
        inside = mask & (np.abs(self.y - 26) > 4)
        self.assertGreater(inside.sum(), 2400)
        self.assertLess(np.quantile(abs(h[inside] - expected[inside]), .95), .1)
        self.assertGreater(np.median(quality[inside]), .999)

    def test_perspective_subpixel_height(self):
        # Two pinholes at ±30 m, both looking down at the same textured
        # plane. Invert the cameras here instead of calling the matcher.
        height, distance, focal = 5.37, 148., 158.
        x0, y0 = self.x.mean(), self.y.mean()
        cameras, images = [], []
        for eye in (-30., 30.):
            cameras.append([[focal, 0, -x0, x0 * distance - (x0 + eye) * focal],
                            [0, -focal, -y0, y0 * (distance - focal)],
                            [0, 0, -1, distance]])
            x = (self.x - x0) * (distance - height) / focal + x0 + eye
            y = (self.y - y0) * (distance - height) / focal + y0
            images.append(map_coordinates(self.texture, [y, x], order=3, cval=np.nan))
        h, mask, _ = recover(*images, cameras, self.grid,
                             np.broadcast_to(self.up, self.grid.shape), np.arange(-16, 26, 2))
        self.assertGreater(mask.sum(), 360)
        self.assertLess(abs(np.median(h[mask]) - height), .25)
        self.assertLess(np.quantile(abs(h[mask] - height), .90), .65)

    def test_rejects_weak_geometry_texture_and_ambiguous_or_unbracketed_matches(self):
        repeated = .5 + .25 * np.cos(self.x * np.pi / 2)
        flat = self.x * 0
        for a, b, cameras in (
                (self.texture, self.texture, [self.cameras[0]] * 2),
                (flat, flat, self.cameras),
                (repeated, repeated, self.cameras),
                (np.roll(self.texture, 4, axis=1), np.roll(self.texture, -4, axis=1), self.cameras)):
            heights, support, _ = recover(a, b, cameras, self.grid, self.up, self.levels)
            self.assertFalse(support.any())
            self.assertTrue(np.isnan(heights).all())

    def test_bad_geometry_and_levels(self):
        for cameras, xyz, up, levels in (
                (self.cameras[:, :2], self.grid, self.up, self.levels),
                (self.cameras, self.x, self.up, self.levels),
                (self.cameras, self.grid, [0, 0, .5], self.levels),
                (self.cameras, self.grid, self.up, self.levels**2),
                (self.cameras, self.grid, self.up, self.levels[::-1])):
            with self.assertRaises(ValueError):
                recover(self.texture, self.texture, cameras, xyz, up, levels)


if __name__ == "__main__":
    unittest.main()
