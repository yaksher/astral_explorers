import unittest

import numpy as np

from relief import photo_relief
from photometry import recover


class Relief(unittest.TestCase):
    def test_unlit_mosaic_boundary_and_constant_albedo(self):
        mask = np.ones((64, 128))
        mask[:32] = 0
        for value in (0.1, 0.8):
            image = np.where(mask, value, np.nan)
            height, coverage = photo_relief(image, mask, 1000)
            self.assertTrue(np.all(np.abs(height) < 1.e-9))
            self.assertTrue((coverage[:32] == 0).all())
            self.assertGreater(coverage[38, 17], coverage[32, 17])
            self.assertEqual(coverage[-1, 17], 1)

    def test_contrast_reversal_and_longitude_wrap(self):
        image = np.zeros((64, 128))
        image[28:36, :4] = 0.75
        valid = np.ones_like(image)
        height, _ = photo_relief(image, valid, 500)
        reverse, _ = photo_relief(1.0 - np.roll(image, 13, 1), valid, 500)
        np.testing.assert_allclose(np.roll(height, 13, 1), reverse, atol=1.e-10)
        self.assertLessEqual(np.max(np.abs(height)), 500)
        self.assertGreater(np.ptp(height[:, -1]), 100)

    def test_reject_invalid_samples(self):
        image = np.ones((4, 8))
        for values, mask, amp in [(image, image, -10), (image * 2, image, 10),
                                  (image, image * 0, 10), (image, image.T, 10)]:
            with self.assertRaises(ValueError):
                photo_relief(values, mask, amp)

    def test_calibrated_relief_with_variable_albedo_and_cast_shadows(self):
        # Analytic dome. The mean reference is the only height constraint.
        y, x = (np.mgrid[-12:13, -20:21] * 2.5)
        truth = 420 - 0.002 * x**2 - 0.003 * y**2 + 0.02 * y
        normal = np.stack([0.004 * x, 0.02 - 0.006 * y, np.ones_like(x)])
        normal /= np.linalg.norm(normal, axis=0)
        albedo = np.where(x + y > 0, 0.25, 0.7)
        sun = np.array([[1, -1, 2], [-1, 1, 2], [1, 1, 2], [-1, -1, 2]])
        images = np.einsum("ij,jyx->iyx", sun / np.sqrt(6), normal) * albedo
        images[1, 4:9] = 0
        images[2, -9:] = np.nan
        h, support = recover(images, sun, 2.5, np.full_like(x, truth.mean()))
        np.testing.assert_allclose(h, truth, atol=1.e-10, rtol=0)
        self.assertTrue(support.all())
        with self.assertRaisesRegex(ValueError, "independent"):
            recover(images, np.tile(sun[0], (4, 1)), 2.5)


if __name__ == "__main__":
    unittest.main()
