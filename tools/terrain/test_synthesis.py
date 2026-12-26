"""Independent checks of real, 4π-normalized spherical harmonic synthesis."""

import math
import unittest

import numpy as np
from scipy.special import lpmv

from synthesize import synthesize


def coordinates(width):
    theta = np.pi * (np.arange(width // 2) + 0.5)[:, None] / (width // 2)
    longitude = -np.pi + 2 * np.pi * (np.arange(width) + 0.5)[None, :] / width
    return np.cos(theta), np.sin(theta), longitude


class SynthesisTests(unittest.TestCase):
    def test_constant_and_cartesian_axes(self):
        width = 32
        z, equatorial, lon = coordinates(width)
        c = np.zeros((2, 2))
        s = np.zeros_like(c)
        for degree, order, sine, expected in (
            (0, 0, False, np.full((width // 2, width), 1.0)),
            (1, 0, False, np.sqrt(3) * z * np.ones_like(lon)),
            (1, 1, False, np.sqrt(3) * equatorial * np.cos(lon)),
            (1, 1, True, np.sqrt(3) * equatorial * np.sin(lon)),
        ):
            with self.subTest(degree=degree, order=order, sine=sine):
                c.fill(0)
                s.fill(0)
                (s if sine else c)[degree, order] = 1
                result = synthesize(c, s, width)
                self.assertEqual(result.shape, (width // 2, width))
                self.assertEqual(result.dtype, np.float64)
                np.testing.assert_allclose(result, expected, atol=2e-14)

    def test_degree_two_closed_forms(self):
        width = 32
        z, equatorial, lon = coordinates(width)
        for order, polynomial in (
            (0, np.sqrt(5) / 2 * (3 * z**2 - 1)),
            (1, np.sqrt(15) * z * equatorial),
            (2, np.sqrt(15) / 2 * equatorial**2),
        ):
            with self.subTest(order=order):
                c = np.zeros((3, 3))
                s = np.zeros_like(c)
                c[2, order] = 1.25
                if order:
                    s[2, order] = -0.75
                expected = polynomial * (1.25 * np.cos(order * lon)
                                         - (0.75 * np.sin(order * lon) if order else 0))
                np.testing.assert_allclose(synthesize(c, s, width), expected, atol=2e-14)

    def test_random_model_against_scipy(self):
        width, degree = 40, 7
        z, _, lon = coordinates(width)
        rng = np.random.default_rng(514)
        c = np.tril(rng.normal(size=(degree + 1, degree + 1)))
        s = np.tril(rng.normal(size=c.shape))
        expected = np.zeros((width // 2, width))
        for n in range(degree + 1):
            for m in range(n + 1):
                # scipy's lpmv includes the Condon–Shortley phase.
                norm = math.sqrt((2 * n + 1) * (2 if m else 1)
                                 * math.factorial(n - m) / math.factorial(n + m))
                p = (-1)**m * norm * lpmv(m, n, z)
                expected += p * (c[n, m] * np.cos(m * lon) + s[n, m] * np.sin(m * lon))
        np.testing.assert_allclose(synthesize(c, s, width), expected, rtol=2e-13, atol=2e-13)

    def test_nyquist_order_rejected(self):
        with self.assertRaises(ValueError):
            synthesize(np.zeros((9, 9)), np.zeros((9, 9)), 16)


if __name__ == "__main__":
    unittest.main()
